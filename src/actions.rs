//! 动作校验、结算执行与确定性超时兜底
//!
//! 职责：
//!   1. 校验各阶段动作合法性并返回清晰的中文拒因。
//!   2. 按权威状态机执行谋划出牌/摸牌/喝威士忌与劫掠结算，维护 `reenter_phase`。
//!   3. 提供 100% 合法且必定收敛的超时兜底动作。

use alloc::{
    collections::BTreeSet,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use plugin_sdk::{PluginRng, abi::*};
use serde_json::{Value, json};

use super::{
    cards::{ActionKind, Character, TurnSlot},
    state::{Board, Pending, PlayedEntry, Stage},
};

impl Board {
    /// 校验给定玩家在当前状态下提交的动作是否合法。
    pub fn validate(&self, actor_id: &str, action: &GameAction) -> ValidationResult {
        if self.stage == Stage::Over {
            return invalid("对局已经结束");
        }
        if !self.has_seat(actor_id) {
            return invalid("你不是本局参战席位");
        }
        if self.active_actor().as_deref() != Some(actor_id) {
            return invalid("尚未轮到你行动");
        }

        match self.stage {
            Stage::Schemin => self.validate_schemin(actor_id, action),
            Stage::Stealin => self.validate_stealin(actor_id, action),
            Stage::Over => invalid("对局已结束"),
        }
    }

    fn validate_schemin(&self, actor_id: &str, action: &GameAction) -> ValidationResult {
        let Some(ps) = self.players.get(actor_id) else {
            return invalid("找不到玩家状态");
        };
        match action.action_type.as_str() {
            "draw_cards" => {
                if !action.payload.is_object() {
                    return invalid("载荷必须为 JSON 对象");
                }
                valid()
            }
            "drink_whiskey" => {
                if ps.whiskey_normal == 0 && ps.whiskey_old == 0 {
                    return invalid("你当前没有可饮用的威士忌");
                }
                valid()
            }
            "play_card" => {
                let Some(cid) = action.payload.get("card_id").and_then(Value::as_str) else {
                    return invalid("缺少手牌编号 card_id");
                };
                let Some(card) = ps.hand.iter().find(|c| c.id == cid) else {
                    return invalid("该牌不在你的手牌中");
                };
                if !card.kind.is_playable() {
                    return invalid("中弹卡无法在谋划阶段打出");
                }
                valid()
            }
            "play_hidden" => {
                if !self.ghost_can_hide(actor_id) {
                    return invalid("仅幽灵在每轮第 1 个非隧道槽位可选择暗置出牌");
                }
                let Some(cid) = action.payload.get("card_id").and_then(Value::as_str) else {
                    return invalid("缺少手牌编号 card_id");
                };
                let Some(card) = ps.hand.iter().find(|c| c.id == cid) else {
                    return invalid("该牌不在你的手牌中");
                };
                if !card.kind.is_playable() {
                    return invalid("中弹卡无法在谋划阶段打出");
                }
                valid()
            }
            _ => invalid("谋划阶段不支持该动作"),
        }
    }

    fn validate_stealin(&self, actor_id: &str, action: &GameAction) -> ValidationResult {
        match &self.pending {
            Some(Pending::Move {
                actor_id: who,
                dests,
                ..
            }) if who == actor_id => {
                if action.action_type != "resolve_move" {
                    return invalid("当前需要选择移动目的地");
                }
                let Some(code) = action.payload.get("dest").and_then(Value::as_str) else {
                    return invalid("缺少目的地字段 dest");
                };
                if !dests.iter().any(|d| d.code == code) {
                    return invalid("所选目的地不合法");
                }
                valid()
            }
            Some(Pending::Target {
                actor_id: who,
                targets,
                max_targets,
                ..
            }) if who == actor_id => {
                if action.action_type != "resolve_target" {
                    return invalid("当前需要选择动作目标");
                }
                if *max_targets <= 1 {
                    let Some(tid) = action.payload.get("target_id").and_then(Value::as_str) else {
                        return invalid("缺少目标字段 target_id");
                    };
                    if !targets.iter().any(|t| t == tid) {
                        return invalid("所选目标不在合法射程内");
                    }
                    valid()
                } else {
                    let Some(arr) = action.payload.get("target_ids").and_then(Value::as_array) else {
                        return invalid("双枪射击需提供目标列表 target_ids");
                    };
                    if arr.is_empty() || arr.len() > *max_targets as usize {
                        return invalid("双枪目标数量超出范围");
                    }
                    let mut uniq = BTreeSet::new();
                    for v in arr {
                        let Some(tid) = v.as_str() else {
                            return invalid("目标列表元素必须为字符串");
                        };
                        if !targets.iter().any(|t| t == tid) || !uniq.insert(tid) {
                            return invalid("双枪目标重复或不在合法射程内");
                        }
                    }
                    valid()
                }
            }
            Some(Pending::Rob {
                actor_id: who,
                options,
            }) if who == actor_id => {
                if action.action_type != "resolve_rob" {
                    return invalid("当前需要选择要劫掠的战利品或人质");
                }
                let Some(code) = action.payload.get("choice").and_then(Value::as_str) else {
                    return invalid("缺少战利品选项字段 choice");
                };
                if !options.iter().any(|o| o.code == code) {
                    return invalid("该位置不存在所选战利品");
                }
                valid()
            }
            Some(Pending::Idea {
                actor_id: who,
                choices,
            }) if who == actor_id => {
                if action.action_type != "resolve_idea" {
                    return invalid("当前需要为奇思妙想选择一项行动");
                }
                let Some(code) = action.payload.get("idea").and_then(Value::as_str) else {
                    return invalid("缺少行动选项字段 idea");
                };
                if !choices.iter().any(|c| c == code) {
                    return invalid("不支持的奇思妙想行动选项");
                }
                valid()
            }
            _ => invalid("当前没有待结算的劫掠选择"),
        }
    }

    /// 幽灵是否处于每轮第 1 槽位且非隧道（可自由选明暗出牌）。
    pub fn ghost_can_hide(&self, actor_id: &str) -> bool {
        self.stage == Stage::Schemin
            && self.slot_idx == 0
            && self.current_slot() != Some(TurnSlot::Tunnel)
            && self
                .players
                .get(actor_id)
                .is_some_and(|p| p.character == Character::Ghost)
    }

    /// 执行已通过校验的动作，返回最新状态、事件与是否需要重入阶段计时器。
    pub fn apply(
        &mut self,
        actor_id: &str,
        action: &GameAction,
        rng: &mut impl PluginRng,
    ) -> Result<(Vec<NewEvent>, bool), AbiError> {
        let check = self.validate(actor_id, action);
        if let ValidationResult::Invalid { code, message, .. } = check {
            return Err(AbiError::new(code, message));
        }

        let old_phase = self.phase();
        let old_decision = self.decision_token();
        let mut events = Vec::new();

        match self.stage {
            Stage::Schemin => {
                self.apply_schemin(actor_id, action, rng, &mut events);
            }
            Stage::Stealin => {
                self.apply_stealin(actor_id, action, rng, &mut events);
            }
            Stage::Over => {}
        }

        let new_phase = self.phase();
        let same_beat = new_phase.name == old_phase.name && new_phase.round_num == old_phase.round_num;
        let speaker_changed = new_phase.active_speaker_id != old_phase.active_speaker_id;
        let decision_changed = self.decision_token().is_some() && self.decision_token() != old_decision;
        // 同一轮里换了一道选择题，也要重开阶段计时，避免下一问被上一问的界面吞掉。
        let reenter = same_beat && (speaker_changed || decision_changed);

        Ok((events, reenter))
    }

    fn apply_schemin(
        &mut self,
        actor_id: &str,
        action: &GameAction,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        let actor_name = self.seat_name(actor_id).to_string();
        match action.action_type.as_str() {
            "drink_whiskey" => {
                let old_used = {
                    let ps = self.players.get_mut(actor_id).unwrap();
                    if ps.whiskey_old > 0 {
                        ps.whiskey_old -= 1;
                        ps.extra_play_pending = true;
                        true
                    } else {
                        ps.whiskey_normal = ps.whiskey_normal.saturating_sub(1);
                        false
                    }
                };
                if old_used {
                    self.summary = format!("{actor_name} 畅饮陈年威士忌，本回合出牌后可立即连出一张！");
                    events.push(NewEvent {
                        event_type: "whiskey_drunk".into(),
                        actor_id: Some(actor_id.into()),
                        payload: json!({
                            "kind": "old",
                            "title": format!("{actor_name} 喝陈年威士忌"),
                            "detail": self.summary,
                        }),
                        visibility: VisibilityScope::Public,
                    });
                } else {
                    let drawn = self.draw_cards_for(actor_id, 2, rng, events);
                    self.summary = format!("{actor_name} 喝下普通威士忌，补摸 {drawn} 张手牌！");
                    events.push(NewEvent {
                        event_type: "whiskey_drunk".into(),
                        actor_id: Some(actor_id.into()),
                        payload: json!({
                            "kind": "normal",
                            "drawn": drawn,
                            "title": format!("{actor_name} 喝威士忌"),
                            "detail": self.summary,
                        }),
                        visibility: VisibilityScope::Public,
                    });
                }
            }
            "draw_cards" => {
                let drawn = self.draw_cards_for(actor_id, 3, rng, events);
                self.summary = format!("{actor_name} 选择弃权，补摸了 {drawn} 张手牌。");
                events.push(NewEvent {
                    event_type: "player_drew".into(),
                    actor_id: Some(actor_id.into()),
                    payload: json!({
                        "drawn": drawn,
                        "title": format!("{actor_name} 摸牌"),
                        "detail": self.summary,
                    }),
                    visibility: VisibilityScope::Public,
                });
                self.advance_schemin(rng, events);
            }
            "play_card" | "play_hidden" => {
                let cid = action.payload["card_id"].as_str().unwrap_or("");
                let ps = self.players.get_mut(actor_id).unwrap();
                let pos = ps.hand.iter().position(|c| c.id == cid).unwrap();
                let card = ps.hand.remove(pos);
                let ch = ps.character;
                let face_down = action.action_type == "play_hidden"
                    || self.current_slot() == Some(TurnSlot::Tunnel);

                self.action_stack.push(PlayedEntry {
                    actor_id: actor_id.into(),
                    card_id: card.id,
                    kind: card.kind,
                    face_down,
                    revealed: !face_down,
                });

                if face_down {
                    self.summary = format!("{actor_name} 背面暗置打出一张行动牌。");
                    events.push(NewEvent {
                        event_type: "card_played_hidden".into(),
                        actor_id: Some(actor_id.into()),
                        payload: json!({
                            "face_down": true,
                            "card_asset": "back",
                            "title": format!("{actor_name} 暗置出牌"),
                            "detail": self.summary,
                        }),
                        visibility: VisibilityScope::Public,
                    });
                } else {
                    let card_asset = card.kind.asset_id(ch);
                    self.summary = format!("{actor_name} 明牌打出「{}」。", card.kind.label());
                    events.push(NewEvent {
                        event_type: "card_played".into(),
                        actor_id: Some(actor_id.into()),
                        payload: json!({
                            "action_code": card.kind.code(),
                            "action_label": card.kind.label(),
                            "asset_id": card_asset,
                            "card_asset": card_asset,
                            "title": format!("{actor_name} · {}", card.kind.label()),
                            "detail": self.summary,
                        }),
                        visibility: VisibilityScope::Public,
                    });
                }

                self.advance_schemin(rng, events);
            }
            _ => {}
        }
    }

    fn apply_stealin(
        &mut self,
        actor_id: &str,
        action: &GameAction,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        match pending {
            Pending::Move {
                mode,
                victim_id,
                dests,
                ..
            } => {
                let code = action.payload["dest"].as_str().unwrap_or("");
                if let Some(opt) = dests.into_iter().find(|d| d.code == code) {
                    self.apply_move_to(actor_id, mode, victim_id, opt.location, rng, events);
                }
            }
            Pending::Target {
                mode, max_targets, ..
            } => {
                let chosen: Vec<String> = if max_targets <= 1 {
                    action
                        .payload
                        .get("target_id")
                        .and_then(Value::as_str)
                        .map(|s| vec![s.to_string()])
                        .unwrap_or_default()
                } else {
                    action
                        .payload
                        .get("target_ids")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(ToString::to_string)
                                .collect()
                        })
                        .unwrap_or_default()
                };
                self.apply_targets(actor_id, mode, &chosen, rng, events);
            }
            Pending::Rob { options, .. } => {
                let code = action.payload["choice"].as_str().unwrap_or("");
                if let Some(opt) = options.into_iter().find(|o| o.code == code) {
                    self.apply_rob_option(actor_id, &opt, events);
                }
            }
            Pending::Idea { .. } => {
                let kind = match action.payload["idea"].as_str().unwrap_or("rob") {
                    "move" => ActionKind::Move,
                    "floor" => ActionKind::Floor,
                    "shoot" => ActionKind::Shoot,
                    "punch" => ActionKind::Punch,
                    _ => ActionKind::Rob,
                };
                self.resolve_action_kind(actor_id, kind, rng, events);
            }
        }
        // 继续结算行动牌堆中的后续行动
        self.step_stealin(rng, events);
    }

    /// 为超时或离线压测生成 100% 合法且必然推进牌局的确定性兜底动作。
    pub fn fallback(&self, actor_id: &str) -> Option<GameAction> {
        if self.active_actor().as_deref() != Some(actor_id) {
            return None;
        }
        match self.stage {
            Stage::Over => None,
            Stage::Schemin => {
                let ps = self.players.get(actor_id)?;
                if let Some(card) = ps.hand.iter().find(|c| c.kind.is_playable()) {
                    Some(GameAction {
                        action_type: "play_card".into(),
                        payload: json!({ "card_id": card.id }),
                        expected_phase_seq: None,
                        client_req_id: None,
                    })
                } else {
                    Some(GameAction {
                        action_type: "draw_cards".into(),
                        payload: json!({}),
                        expected_phase_seq: None,
                        client_req_id: None,
                    })
                }
            }
            Stage::Stealin => match &self.pending {
                Some(Pending::Move { dests, .. }) => dests.first().map(|d| GameAction {
                    action_type: "resolve_move".into(),
                    payload: json!({ "dest": d.code }),
                    expected_phase_seq: None,
                    client_req_id: None,
                }),
                Some(Pending::Target {
                    targets,
                    max_targets,
                    ..
                }) => {
                    if *max_targets <= 1 {
                        targets.first().map(|t| GameAction {
                            action_type: "resolve_target".into(),
                            payload: json!({ "target_id": t }),
                            expected_phase_seq: None,
                            client_req_id: None,
                        })
                    } else {
                        let pick: Vec<&String> =
                            targets.iter().take(*max_targets as usize).collect();
                        Some(GameAction {
                            action_type: "resolve_target".into(),
                            payload: json!({ "target_ids": pick }),
                            expected_phase_seq: None,
                            client_req_id: None,
                        })
                    }
                }
                Some(Pending::Rob { options, .. }) => options.first().map(|o| GameAction {
                    action_type: "resolve_rob".into(),
                    payload: json!({ "choice": o.code }),
                    expected_phase_seq: None,
                    client_req_id: None,
                }),
                Some(Pending::Idea { choices, .. }) => choices.first().map(|c| GameAction {
                    action_type: "resolve_idea".into(),
                    payload: json!({ "idea": c }),
                    expected_phase_seq: None,
                    client_req_id: None,
                }),
                None => None,
            },
        }
    }
}

fn valid() -> ValidationResult {
    ValidationResult::Valid
}

fn invalid(reason: &str) -> ValidationResult {
    ValidationResult::Invalid {
        code: "invalid_action".into(),
        message: reason.into(),
        hint: None,
    }
}
