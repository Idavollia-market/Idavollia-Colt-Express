//! 权限裁剪投影、沙盒盘面与回退牌桌
//!
//! 职责：
//!   1. 严格区分普通参战玩家、普通观战与特权视角（上帝/复盘），物理隔离手牌编号、暗置牌、隐藏钱袋面额与警长目标。
//!   2. 所有视角下发沙盒面板与精简回退牌桌；有可用动作时附带行动栏，本人与特权视角保留防窥抽屉。

use alloc::{format, string::{String, ToString}, vec, vec::Vec};
use plugin_sdk::abi::*;
use serde_json::{Value, json};

use super::{
    cards::{ActionKind, Character, HostageKind},
    state::{Board, Pending, Stage, ZoneKind, loc_key},
};

impl Board {
    /// 按查看者权限生成裁剪视图与声明式牌桌指令。
    pub fn project(&self, viewer: ViewerContext) -> ProjectedView {
        let mine = viewer.access == ViewerAccess::Player && self.has_seat(&viewer.viewer_id);
        let god = matches!(
            viewer.access,
            ViewerAccess::GameMaster
                | ViewerAccess::AuthorizedSpectator
                | ViewerAccess::AuthorizedReplay
        );

        let mut actions = Vec::new();
        if mine && self.active_actor().as_deref() == Some(viewer.viewer_id.as_str()) {
            self.offer_actions(&viewer.viewer_id, &mut actions);
        }
        let mut ui = vec![layout(
            column([
                item(StageComponent::SandboxPanel).height(auto()),
                item(self.build_table(&viewer, mine, god)).height(auto()),
            ])
            .gap(GapToken::Md),
        )];
        if mine || god {
            ui.push(UiDirective::SecretDrawer {
                entries: if god {
                    self.god_secrets()
                } else {
                    self.player_secrets(&viewer.viewer_id)
                },
                press_to_reveal: !god,
            });
        }

        let viewer_id = viewer.viewer_id;
        ProjectedView {
            room_id: self.room_id.clone(),
            viewer_id: viewer_id.clone(),
            phase: self.stage.id().into(),
            phase_seq: 0,
            round_num: self.round_num,
            floor_mode: FloorMode::Sequential,
            active_speaker_id: self.active_actor(),
            players: self.seats.clone(),
            public_state: self.public_state(),
            private_state: if mine {
                self.private_state(&viewer_id)
            } else if god {
                self.god_private_state()
            } else {
                json!({})
            },
            allowed_actions: actions,
            ui_directives: ui,
        }
    }

    /// 构造全局公开状态（严格不含任何私有 `card_id`、暗置行动内容、未翻开钱袋面额或警长目标）。
    ///
    /// 遵循“真人与 AI 信息对等 + 源头瘦身”原则：省略视觉素材键、衍生中文副本与常态空壳字段，
    /// 公开槽位进度、劫掠游标与伤势/通缉等决策关键事实。
    pub fn public_state(&self) -> Value {
        let mut public = serde_json::Map::new();
        public.insert("summary".into(), json!(self.summary));

        let over = self.stage == Stage::Over;
        let (final_scores, _) = if over {
            self.final_scores()
        } else {
            Default::default()
        };

        public.insert("mode".into(), json!(self.mode.code()));
        public.insert("num_cars".into(), json!(self.num_cars));
        if let Some(prison) = self.prison_car {
            public.insert("prison_car".into(), json!(prison));
        }
        if self.mode.has_stagecoach() {
            public.insert("stagecoach_pos".into(), json!(self.stagecoach_pos));
        }
        if let Some(marshal_car) = self.npc_marshal_car {
            public.insert("npc_marshal_car".into(), json!(marshal_car));
        }
        if let Some(shotgun) = self.shotgun_loc {
            public.insert("shotgun_loc".into(), json!(loc_key(shotgun)));
        }
        if !over && let Some(first) = self.seats.get(self.first_seat_idx) {
            public.insert("first_seat_id".into(), json!(first.actor_id));
        }

        let round_cards = self.public_round_cards();
        if !round_cards.is_empty() {
            public.insert("round_cards".into(), json!(round_cards));
        }
        if !over && let Some(card) = self.current_round_card() {
            let slots: Vec<&str> = card.slots.iter().map(|slot| slot.label()).collect();
            public.insert("round_slots".into(), json!(slots));
        }
        if self.stage == Stage::Schemin {
            public.insert("slot_index".into(), json!(self.slot_idx));
            if self.speed_second {
                public.insert("speed_second".into(), json!(true));
            }
            if self
                .active_actor()
                .is_some_and(|id| self.ghost_can_hide(&id))
            {
                public.insert("ghost_can_hide".into(), json!(true));
            }
        } else if self.stage == Stage::Stealin {
            public.insert(
                "resolve_index".into(),
                json!(self.resolve_cursor.saturating_sub(1)),
            );
        }

        let map_loot = self.public_map_loot();
        if map_loot.as_object().is_some_and(|map| !map.is_empty()) {
            public.insert("map_loot".into(), map_loot);
        }

        if let Some(pending) = self.pending_public() {
            public.insert("pending".into(), pending);
        }

        let seat_summaries: Vec<Value> = self
            .seats
            .iter()
            .filter_map(|s| {
                let p = self.players.get(&s.actor_id)?;
                let mut seat = serde_json::Map::new();
                seat.insert("actor_id".into(), json!(s.actor_id));
                seat.insert("character".into(), json!(p.character.code()));
                seat.insert("loc".into(), json!(loc_key(p.location)));
                seat.insert("hand_count".into(), json!(p.hand.len()));
                seat.insert("bullets_left".into(), json!(p.bullets_left));
                if p.bullets_fired > 0 {
                    seat.insert("bullets_fired".into(), json!(p.bullets_fired));
                }
                let purse_count = p.purse_count();
                if purse_count > 0 {
                    seat.insert("purse_count".into(), json!(purse_count));
                }
                let public_wealth = p.public_wealth();
                if public_wealth > 0 {
                    seat.insert("public_wealth".into(), json!(public_wealth));
                }
                if !p.hostages.is_empty() {
                    let codes: Vec<&str> = p.hostages.iter().map(|h| h.code()).collect();
                    seat.insert("hostages".into(), json!(codes));
                }
                let whiskey = p.whiskey_normal + p.whiskey_old;
                if whiskey > 0 {
                    seat.insert("whiskey".into(), json!(whiskey));
                }
                if p.imprisoned {
                    seat.insert("imprisoned".into(), json!(true));
                }
                if p.partner_freed {
                    seat.insert("partner_freed".into(), json!(true));
                }
                if p.wanted_captured {
                    seat.insert("wanted_captured".into(), json!(true));
                }
                if p.captured_wanteds > 0 {
                    seat.insert("captured_wanteds".into(), json!(p.captured_wanteds));
                }
                if p.wound_no_rob {
                    seat.insert("wound_no_rob".into(), json!(true));
                }
                if p.wound_no_punch {
                    seat.insert("wound_no_punch".into(), json!(true));
                }
                if p.extra_play_pending {
                    seat.insert("extra_play_pending".into(), json!(true));
                }
                if p.character.is_marshal() && p.times_punched > 0 {
                    seat.insert("times_punched".into(), json!(p.times_punched));
                }
                if p.times_shot > 0
                    && (p.character.is_marshal() || p.hostages.contains(&HostageKind::Teacher))
                {
                    seat.insert("times_shot".into(), json!(p.times_shot));
                }
                if over && let Some(&score) = final_scores.get(&s.actor_id) {
                    seat.insert("final_score".into(), json!(score));
                }
                Some(Value::Object(seat))
            })
            .collect();
        if !seat_summaries.is_empty() {
            public.insert("seats".into(), Value::Array(seat_summaries));
        }

        if !self.action_stack.is_empty() {
            let stack_public: Vec<Value> = self
                .action_stack
                .iter()
                .map(|e| {
                    if e.revealed || over {
                        json!({
                            "actor_id": e.actor_id,
                            "action": e.kind.code(),
                        })
                    } else {
                        json!({
                            "actor_id": e.actor_id,
                            "hidden": true,
                        })
                    }
                })
                .collect();
            public.insert("action_stack".into(), Value::Array(stack_public));
        }

        Value::Object(public)
    }

    /// 各地图楼层的公开战利品计数（跳过空地点；钱袋只计件数，不带面额）。
    fn public_map_loot(&self) -> Value {
        let mut map = serde_json::Map::new();
        for (key, items) in &self.map_loot {
            if items.is_empty() {
                continue;
            }
            let mut counts = serde_json::Map::new();
            for item in items {
                let code = item.kind.public_code();
                let next = counts.get(code).and_then(Value::as_u64).unwrap_or(0) + 1;
                counts.insert(code.to_string(), json!(next));
            }
            map.insert(key.clone(), Value::Object(counts));
        }
        if !self.stagecoach_hostages.is_empty() {
            let top = self.stagecoach_hostages[0];
            map.insert(
                "sc_hostages".into(),
                json!({
                    "count": self.stagecoach_hostages.len(),
                    "top": top.code(),
                }),
            );
        }
        Value::Object(map)
    }

    /// 已翻开的回合牌代号列表（按轮次顺序，未翻开的不占位）。
    fn public_round_cards(&self) -> Vec<&str> {
        let shown = if self.stage == Stage::Over {
            self.round_deck.len()
        } else {
            self.round_num as usize
        };
        self.round_deck
            .iter()
            .take(shown)
            .map(|card| card.id.as_str())
            .collect()
    }

    /// 当前挂起决策里可以公开的紧凑选项（不含视觉素材键、冗余文案、手牌编号与钱袋面额）。
    fn pending_public(&self) -> Option<Value> {
        match &self.pending {
            Some(Pending::Move {
                dests,
                mode,
                victim_id,
                ..
            }) => {
                let mut obj = serde_json::Map::new();
                obj.insert("kind".into(), json!("move"));
                obj.insert("mode".into(), json!(super::state::move_mode_tag(*mode)));
                if let Some(victim) = victim_id {
                    obj.insert("victim_id".into(), json!(victim));
                }
                let codes: Vec<&str> = dests.iter().map(|dest| dest.code.as_str()).collect();
                obj.insert("dests".into(), json!(codes));
                Some(Value::Object(obj))
            }
            Some(Pending::Target {
                targets,
                max_targets,
                mode,
                ..
            }) => {
                let mut obj = serde_json::Map::new();
                obj.insert("kind".into(), json!("target"));
                obj.insert("mode".into(), json!(super::state::target_mode_tag(*mode)));
                obj.insert("targets".into(), json!(targets));
                if *max_targets > 1 {
                    obj.insert("max_targets".into(), json!(max_targets));
                }
                Some(Value::Object(obj))
            }
            Some(Pending::Rob { options, .. }) => {
                let codes: Vec<&str> = options.iter().map(|option| option.code.as_str()).collect();
                Some(json!({
                    "kind": "rob",
                    "options": codes,
                }))
            }
            Some(Pending::Idea { choices, .. }) => Some(json!({
                "kind": "idea",
                "choices": choices,
            })),
            None => None,
        }
    }

    /// 构造单个参战玩家的私密状态（仅含本人手牌编号、牌库/弃牌数、隐藏钱袋明细、威士忌明细与警长个人目标）。
    fn private_state(&self, actor_id: &str) -> Value {
        let Some(ps) = self.players.get(actor_id) else {
            return json!({});
        };
        let mut obj = serde_json::Map::new();
        if !ps.hand.is_empty() {
            let hand: Vec<Value> = ps
                .hand
                .iter()
                .map(|c| {
                    json!({
                        "card_id": c.id,
                        "kind": c.kind.hand_kind(),
                    })
                })
                .collect();
            obj.insert("hand".into(), Value::Array(hand));
        }
        obj.insert("deck_count".into(), json!(ps.deck.len()));
        if !ps.discard.is_empty() {
            obj.insert("discard_count".into(), json!(ps.discard.len()));
        }
        let purse_values: Vec<u32> = ps
            .loot
            .iter()
            .filter_map(|i| match i.kind {
                super::cards::LootKind::Purse(v) => Some(v),
                _ => None,
            })
            .collect();
        if !purse_values.is_empty() {
            obj.insert("purse_values".into(), json!(purse_values));
        }
        if ps.whiskey_normal > 0 {
            obj.insert("whiskey_normal".into(), json!(ps.whiskey_normal));
        }
        if ps.whiskey_old > 0 {
            obj.insert("whiskey_old".into(), json!(ps.whiskey_old));
        }

        if ps.character.is_marshal() {
            let goals: Vec<Value> = self
                .marshal_goals
                .iter()
                .map(|g| {
                    let mut entry = serde_json::Map::new();
                    entry.insert("kind".into(), json!(g.code()));
                    if let Some(target) = g.target_character()
                        && let Some((id, _)) = self.players.iter().find(|(_, p)| p.character == target)
                    {
                        entry.insert("target_id".into(), json!(id));
                    }
                    entry.insert("done".into(), json!(self.marshal_goal_done(*g)));
                    Value::Object(entry)
                })
                .collect();
            obj.insert("marshal_goals".into(), Value::Array(goals));
            obj.insert("marshal_goals_done".into(), json!(self.marshal_goals_completed()));
        }
        Value::Object(obj)
    }

    /// 构造上帝观战/复盘特权私有视图。
    fn god_private_state(&self) -> Value {
        let mut hands = serde_json::Map::new();
        for seat in &self.seats {
            let mut secret = self.private_state(&seat.actor_id);
            if let Some(player) = self.players.get(&seat.actor_id) {
                secret["hand_faces"] = json!(player
                    .hand
                    .iter()
                    .map(|card| json!({
                        "kind": card.kind.label(),
                        "asset": card.kind.asset_id(player.character),
                    }))
                    .collect::<Vec<_>>());
            }
            hands.insert(seat.actor_id.clone(), secret);
        }
        json!({
            "all_players": hands,
            "marshal_goals_done": self.marshal_goals_completed(),
        })
    }

    /// 构造普通玩家私密抽屉条目。
    fn player_secrets(&self, actor_id: &str) -> Vec<SecretEntry> {
        let Some(ps) = self.players.get(actor_id) else {
            return vec![];
        };
        let mut entries = vec![SecretEntry {
            label: format!("角色 · {}", ps.character.name()),
            content: ps.character.power_desc().into(),
            asset_id: Some(ps.character.portrait_asset().into()),
        }];

        if !ps.character.is_marshal() {
            let purses: Vec<String> = ps
                .loot
                .iter()
                .filter_map(|i| match i.kind {
                    super::cards::LootKind::Purse(v) => Some(format!("${v}")),
                    _ => None,
                })
                .collect();
            let total_est = ps.public_wealth() + ps.hidden_purse_total() + if ps.partner_freed { 500 } else { 0 };
            entries.push(SecretEntry {
                label: "隐秘钱袋与身家".into(),
                content: if purses.is_empty() {
                    format!("暂无钱袋 · 当前已知身家 ${total_est}（余弹 {} 发）", ps.bullets_left)
                } else {
                    format!(
                        "钱袋明细：{}（合计 ${}）· 当前总身家约 ${total_est}",
                        purses.join("、"),
                        ps.hidden_purse_total()
                    )
                },
                asset_id: Some("loot_purse".into()),
            });
        } else {
            let goal_lines: Vec<String> = self
                .marshal_goals
                .iter()
                .map(|g| {
                    let mark = if self.marshal_goal_done(*g) { "[已达成]" } else { "[进行中]" };
                    format!("{mark} {}", g.description())
                })
                .collect();
            entries.push(SecretEntry {
                label: format!("警长目标（{}/5，达 4 项即胜）", self.marshal_goals_completed()),
                content: goal_lines.join("；"),
                asset_id: Some("goal_marshal".into()),
            });
        }

        if ps.whiskey_normal > 0 || ps.whiskey_old > 0 {
            entries.push(SecretEntry {
                label: "随身威士忌".into(),
                content: format!(
                    "普通酒瓶 {} 瓶（补 2 牌），陈年酒瓶 {} 瓶（连出一张）",
                    ps.whiskey_normal, ps.whiskey_old
                ),
                asset_id: Some("card_whiskey".into()),
            });
        }

        entries
    }

    /// 构造上帝视角的私密抽屉条目。
    fn god_secrets(&self) -> Vec<SecretEntry> {
        let mut entries = Vec::new();
        for seat in &self.seats {
            if let Some(ps) = self.players.get(&seat.actor_id) {
                entries.push(SecretEntry {
                    label: format!("{}（{}）", seat.display_name, ps.character.name()),
                    content: format!(
                        "位置：{} · 暗袋 ${} · 明财 ${} · 手牌 {} 张（中弹 {}）",
                        self.loc_label(ps.location),
                        ps.hidden_purse_total(),
                        ps.public_wealth(),
                        ps.hand.len(),
                        ps.bullet_cards_in_hand(),
                    ),
                    asset_id: Some(ps.character.portrait_asset().into()),
                });
            }
        }
        if !self.marshal_goals.is_empty() {
            let lines: Vec<String> = self
                .marshal_goals
                .iter()
                .map(|g| format!("{}{}", if self.marshal_goal_done(*g) { "✓" } else { "○" }, g.description()))
                .collect();
            entries.push(SecretEntry {
                label: format!("警长目标（{}/5）", self.marshal_goals_completed()),
                content: lines.join(" · "),
                asset_id: Some("goal_marshal".into()),
            });
        }
        entries
    }

    /// 声明当前行动玩家的合法动作列表。目标点选由沙盒或回退牌桌完成。
    fn offer_actions(&self, actor_id: &str, actions: &mut Vec<AllowedAction>) {
        match self.stage {
            Stage::Schemin => {
                let Some(ps) = self.players.get(actor_id) else {
                    return;
                };
                let playable_cards: Vec<(&String, &'static str)> = ps
                    .hand
                    .iter()
                    .filter(|c| c.kind.is_playable())
                    .map(|c| (&c.id, c.kind.label()))
                    .collect();
                if !playable_cards.is_empty() {
                    let playable_ids: Vec<Value> = playable_cards.iter().map(|(id, _)| json!(id)).collect();
                    let playable_options: Vec<Value> = playable_cards
                        .iter()
                        .map(|(id, label)| json!({ "const": id, "title": label }))
                        .collect();
                    let is_tunnel = self.current_slot() == Some(super::cards::TurnSlot::Tunnel);
                    actions.push(schema(
                        "play_card",
                        if is_tunnel { "隧道暗置出牌" } else { "打出行动牌" },
                        &["card_id"],
                        json!({
                            "card_id": {
                                "title": "要打出的行动牌",
                                "type": "string",
                                "enum": playable_ids,
                                "oneOf": playable_options
                            }
                        }),
                    ));
                    if self.ghost_can_hide(actor_id) {
                        actions.push(schema(
                            "play_hidden",
                            "幽灵暗置出牌",
                            &["card_id"],
                            json!({
                                "card_id": {
                                    "title": "背面暗置打出的行动牌",
                                    "type": "string",
                                    "enum": playable_ids,
                                    "oneOf": playable_options
                                }
                            }),
                        ));
                    }
                }
                actions.push(schema("draw_cards", "弃权摸 3 张牌", &[], json!({})));
                if ps.whiskey_normal > 0 || ps.whiskey_old > 0 {
                    let lbl = if ps.whiskey_old > 0 {
                        "喝陈年威士忌(连动)"
                    } else {
                        "喝威士忌(补2牌)"
                    };
                    actions.push(schema("drink_whiskey", lbl, &[], json!({})));
                }
            }
            Stage::Stealin => match &self.pending {
                Some(Pending::Move { dests, .. }) => {
                    let codes: Vec<Value> = dests.iter().map(|d| json!(d.code)).collect();
                    let options: Vec<Value> = dests
                        .iter()
                        .map(|d| json!({ "const": d.code, "title": d.label }))
                        .collect();
                    actions.push(schema(
                        "resolve_move",
                        "确认移动位置",
                        &["dest"],
                        json!({
                            "dest": { "title": "目的地", "type": "string", "enum": codes, "oneOf": options }
                        }),
                    ));
                }
                Some(Pending::Target {
                    targets,
                    max_targets,
                    ..
                }) => {
                    let tvals: Vec<Value> = targets.iter().map(|t| json!(t)).collect();
                    let toptions: Vec<Value> = targets
                        .iter()
                        .map(|t| {
                            let title = match self.players.get(t) {
                                Some(ps) => format!("{}（{}）", self.seat_name(t), ps.character.name()),
                                None => self.seat_name(t).to_string(),
                            };
                            json!({ "const": t, "title": title })
                        })
                        .collect();
                    if *max_targets <= 1 {
                        actions.push(schema(
                            "resolve_target",
                            "确认目标",
                            &["target_id"],
                            json!({
                                "target_id": { "title": "目标席位", "type": "string", "enum": tvals, "oneOf": toptions }
                            }),
                        ));
                    } else {
                        actions.push(schema(
                            "resolve_target",
                            "确认双枪目标",
                            &["target_ids"],
                            json!({
                                "target_ids": {
                                    "title": "双枪目标（1–2名）",
                                    "type": "array",
                                    "minItems": 1,
                                    "maxItems": max_targets,
                                    "uniqueItems": true,
                                    "items": { "type": "string", "enum": tvals, "oneOf": toptions }
                                }
                            }),
                        ));
                    }
                }
                Some(Pending::Rob { options, .. }) => {
                    let codes: Vec<Value> = options.iter().map(|o| json!(o.code)).collect();
                    let opts: Vec<Value> = options
                        .iter()
                        .map(|o| json!({ "const": o.code, "title": o.label }))
                        .collect();
                    actions.push(schema(
                        "resolve_rob",
                        "确认劫掠目标",
                        &["choice"],
                        json!({
                            "choice": { "title": "战利品或人质", "type": "string", "enum": codes, "oneOf": opts }
                        }),
                    ));
                }
                Some(Pending::Idea { choices, .. }) => {
                    let vals: Vec<Value> = choices.iter().map(|c| json!(c)).collect();
                    let opts: Vec<Value> = choices
                        .iter()
                        .map(|c| {
                            let title = match c.as_str() {
                                "move" => "移动",
                                "floor" => "上下层",
                                "shoot" => "射击",
                                "punch" => "拳击",
                                "rob" => "劫掠",
                                other => other,
                            };
                            json!({ "const": c, "title": title })
                        })
                        .collect();
                    actions.push(schema(
                        "resolve_idea",
                        "发动奇思妙想",
                        &["idea"],
                        json!({
                            "idea": { "title": "执行行动", "type": "string", "enum": vals, "oneOf": opts }
                        }),
                    ));
                }
                None => {}
            },
            Stage::Over => {}
        }
    }

    /// 构筑椭圆牌桌视图（列车居中横排、回合牌居左、行动牌堆居右、手牌扇形展开、全流程零下拉框）。
    fn build_table(&self, viewer: &ViewerContext, mine: bool, god: bool) -> StageComponent {
        let over = self.stage == Stage::Over;
        let winners = self
            .outcome
            .as_ref()
            .map(|o| o.winner_ids.clone())
            .unwrap_or_default();
        let (final_scores, _) = if over {
            self.final_scores()
        } else {
            Default::default()
        };

        let first_id = self
            .seats
            .get(self.first_seat_idx)
            .map(|s| s.actor_id.as_str());

        let seats: Vec<TableSeat> = self
            .seats
            .iter()
            .map(|seat| {
                let Some(ps) = self.players.get(&seat.actor_id) else {
                    return TableSeat {
                        actor_id: seat.actor_id.clone(),
                        status: "待入场".into(),
                        badges: vec![],
                        dimmed: false,
                        concealed: 0,
                        back_asset: Some("back".into()),
                        token_asset: None,
                        shown: vec![],
                        tokens: None,
                    };
                };

                let mut badges = vec![TableBadge {
                    label: ps.character.name().into(),
                    tone: if ps.character.is_marshal() {
                        BadgeTone::Accent
                    } else {
                        BadgeTone::Neutral
                    },
                }];
                if first_id == Some(seat.actor_id.as_str()) && !over {
                    badges.push(TableBadge {
                        label: "先手".into(),
                        tone: BadgeTone::Accent,
                    });
                }
                badges.push(TableBadge {
                    label: self.loc_label(ps.location),
                    tone: if ps.imprisoned {
                        BadgeTone::Danger
                    } else {
                        BadgeTone::Neutral
                    },
                });
                if ps.imprisoned {
                    badges.push(TableBadge {
                        label: "囚禁".into(),
                        tone: BadgeTone::Danger,
                    });
                }
                if ps.wanted_captured {
                    badges.push(TableBadge {
                        label: "通缉被收".into(),
                        tone: BadgeTone::Danger,
                    });
                }
                if ps.whiskey_normal + ps.whiskey_old > 0 {
                    badges.push(TableBadge {
                        label: format!("酒×{}", ps.whiskey_normal + ps.whiskey_old),
                        tone: BadgeTone::Success,
                    });
                }
                if over && winners.contains(&seat.actor_id) {
                    badges.push(TableBadge {
                        label: "胜者".into(),
                        tone: BadgeTone::Success,
                    });
                }

                let status = if over {
                    let score = final_scores.get(&seat.actor_id).copied().unwrap_or(0);
                    if ps.character.is_marshal() {
                        format!("目标 {}/5 · 积分 ${score}", self.marshal_goals_completed())
                    } else {
                        format!("总身家 ${score} · 射弹 {}", ps.bullets_fired)
                    }
                } else if ps.character.is_marshal() {
                    format!("余弹 {} · 通缉 {}", ps.bullets_left, ps.captured_wanteds)
                } else {
                    let mut parts = Vec::new();
                    if ps.public_wealth() > 0 {
                        parts.push(format!("明${}", ps.public_wealth()));
                    }
                    if ps.purse_count() > 0 {
                        parts.push(format!("袋×{}", ps.purse_count()));
                    }
                    if parts.is_empty() {
                        parts.push("无财".into());
                    }
                    parts.push(format!("弹{}", ps.bullets_left));
                    parts.join(" · ")
                };

                let shown = vec![TableCard {
                    instance_id: None,
                    asset_id: ps.character.portrait_asset().into(),
                    alt: ps.character.name().into(),
                    caption: None,
                    detail: Some(ps.character.power_desc().into()),
                    detail_placement: None,
                    face_down: false,
                    pick: None,
                }];

                TableSeat {
                    actor_id: seat.actor_id.clone(),
                    status,
                    badges,
                    dimmed: ps.imprisoned,
                    concealed: if over || (mine && viewer.viewer_id == seat.actor_id) {
                        0
                    } else {
                        ps.hand.len() as u32
                    },
                    back_asset: Some("back".into()),
                    token_asset: if first_id == Some(seat.actor_id.as_str()) {
                        Some("token_sheriff".into())
                    } else {
                        None
                    },
                    shown,
                    tokens: None,
                }
            })
            .collect();

        let mut zones = Vec::new();

        // 1. 左侧牌堆：本局回合牌进度（最上方为当前回合牌，点开可检视前几轮与本轮事件）
        let round_cards: Vec<TableCard> = self
            .round_deck
            .iter()
            .take(self.round_num as usize)
            .enumerate()
            .map(|(i, rc)| {
                let slots_desc: Vec<&str> = rc.slots.iter().map(|s| s.label()).collect();
                TableCard {
                    instance_id: None,
                    asset_id: rc.asset_id.clone(),
                    alt: format!("第{}轮 · {}", i + 1, rc.name),
                    caption: Some(format!("R{} {}", i + 1, rc.name)),
                    detail: Some(format!("槽位：{}。{}", slots_desc.join(" → "), rc.detail)),
                    detail_placement: None,
                    face_down: false,
                    pick: None,
                }
            })
            .collect();
        zones.push(TableZone {
            id: "rounds".into(),
            slot: TableSlot::Pile,
            label: format!("回合牌 ({}/5)", self.round_num),
            when_field: None,
            count: Some(self.round_num),
            order_field: None,
            cards: round_cards,
            drops: None,
                tokens: None,
        });

        let ghost_drop = mine
            && self.active_actor().as_deref() == Some(viewer.viewer_id.as_str())
            && self.ghost_can_hide(&viewer.viewer_id);

        // 沙盒未接管时，标准桌心也展示实际编组，并保留幽灵的明牌落点。
        let cars = (0..self.num_cars)
            .map(|index| {
                let car = ZoneKind::Car(index);
                let name = self.car_label(car);
                let caption = if self.mode.has_stagecoach() && index == self.stagecoach_pos {
                    format!("{name} · 驿马车并行")
                } else {
                    name.clone()
                };
                TableCard {
                    instance_id: None,
                    asset_id: self.car_asset(car).into(),
                    alt: name,
                    caption: Some(caption),
                    detail: None,
                    detail_placement: None,
                    face_down: false,
                    pick: None,
                }
            })
            .collect();
        zones.push(TableZone {
            id: "train".into(),
            slot: TableSlot::Center,
            label: "列车".into(),
            when_field: None,
            count: None,
            order_field: None,
            cards: cars,
            drops: ghost_drop.then(|| vec![TableDrop {
                action_type: "play_card".into(),
                carry_from_field: "card_id".into(),
                label: "明牌打出".into(),
                target_field: None,
                target_ids: None,
                confirm: Some(true),
            }]),
            tokens: None,
        });

        // 3. 右侧牌堆：本轮公共行动牌堆（明牌显示真实行动卡图，暗牌仅对特权或已翻开者展示）
        let stack_cards: Vec<TableCard> = self
            .action_stack
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let show_face = e.revealed || over || god;
                let owner_ch = self
                    .players
                    .get(&e.actor_id)
                    .map(|p| p.character)
                    .unwrap_or(Character::Belle);
                if show_face {
                    TableCard {
                    instance_id: None,
                        asset_id: e.kind.asset_id(owner_ch),
                        alt: format!("#{} {} · {}", i + 1, self.seat_name(&e.actor_id), e.kind.label()),
                        caption: Some(format!("{} {}", self.seat_name(&e.actor_id), e.kind.label())),
                        detail: Some(e.kind.detail().into()),
                        detail_placement: None,
                        face_down: false,
                        pick: None,
                    }
                } else {
                    TableCard {
                    instance_id: None,
                        asset_id: "back".into(),
                        alt: format!("#{} {} · 暗置行动牌", i + 1, self.seat_name(&e.actor_id)),
                        caption: Some(format!("{} 暗牌", self.seat_name(&e.actor_id))),
                        detail: Some("隧道或幽灵暗置打出的行动牌，待劫掠阶段翻开。".into()),
                        detail_placement: None,
                        face_down: true,
                        pick: None,
                    }
                }
            })
            .collect();
        zones.push(TableZone {
            id: "action_stack".into(),
            slot: TableSlot::Pile,
            label: if ghost_drop {
                "行动牌堆(点此暗置)"
            } else {
                "行动牌堆"
            }
            .into(),
            when_field: None,
            count: Some(self.action_stack.len() as u32),
            order_field: None,
            cards: stack_cards,
            drops: ghost_drop.then(|| {
                vec![TableDrop {
                    action_type: "play_hidden".into(),
                    carry_from_field: "card_id".into(),
                    label: "幽灵暗置打出".into(),
                    target_field: None,
                    target_ids: None,
                    confirm: Some(true),
                }]
            }),
            tokens: None,
        });

        // 4. 劫掠阶段候选区：移动落点同时挂在列车楼层和明牌选项上，点一下就结算。
        if mine
            && self.stage == Stage::Stealin
            && self.active_actor().as_deref() == Some(viewer.viewer_id.as_str())
        {
            match &self.pending {
                Some(Pending::Move { dests, .. }) => {
                    let cards = dests
                        .iter()
                        .map(|dest| TableCard {
                    instance_id: None,
                            asset_id: dest.asset_id.clone(),
                            alt: dest.label.clone(),
                            caption: Some(dest.label.clone()),
                            detail: Some(dest.detail.clone()),
                            detail_placement: None,
                            face_down: false,
                            pick: Some(TablePick {
                                action_type: "resolve_move".into(),
                                field: "dest".into(),
                                value: json!(dest.code),
                                requires: vec![],
                                target_ids: vec![],
                                primary: true,
                                await_drop: None,
                                hint: None,
                                confirm: Some(false),
                            }),
                        })
                        .collect();
                    zones.push(TableZone {
                        id: "move_choices".into(),
                        slot: TableSlot::Choices,
                        label: "选择这一步的落点".into(),
                        when_field: None,
                        count: None,
                        order_field: None,
                        cards,
                        drops: None,
                tokens: None,
                    });
                }
                Some(Pending::Rob { options, .. }) => {
                    let cards = options
                        .iter()
                        .map(|o| TableCard {
                    instance_id: None,
                            asset_id: o.asset_id.clone(),
                            alt: o.label.clone(),
                            caption: Some(o.label.clone()),
                            detail: Some(o.detail.clone()),
                            detail_placement: None,
                            face_down: false,
                            pick: Some(TablePick {
                                action_type: "resolve_rob".into(),
                                field: "choice".into(),
                                value: json!(o.code),
                                requires: vec![],
                                target_ids: vec![],
                                primary: true,
                                await_drop: None,
                                hint: None,
                                confirm: Some(false),
                            }),
                        })
                        .collect();
                    zones.push(TableZone {
                        id: "rob_choices".into(),
                        slot: TableSlot::Choices,
                        label: "选择劫掠战利品".into(),
                        when_field: None,
                        count: None,
                        order_field: None,
                        cards,
                        drops: None,
                tokens: None,
                    });
                }
                Some(Pending::Target { targets, max_targets, .. }) if *max_targets <= 1 => {
                    let cards = targets
                        .iter()
                        .filter_map(|target| {
                            let seat = self.seats.iter().find(|seat| seat.actor_id == *target)?;
                            let portrait = self
                                .players
                                .get(target)
                                .map(|player| player.character.portrait_asset().to_string())
                                .unwrap_or_else(|| "char_ghost".into());
                            let name = self
                                .players
                                .get(target)
                                .map(|player| player.character.name())
                                .unwrap_or("");
                            Some(TableCard {
                    instance_id: None,
                                asset_id: portrait,
                                alt: seat.display_name.clone(),
                                caption: Some(format!("{} · {name}", seat.display_name)),
                                detail: Some(self.loc_label(self.players[target].location)),
                                detail_placement: None,
                                face_down: false,
                                pick: Some(TablePick {
                                    action_type: "resolve_target".into(),
                                    field: "target_id".into(),
                                    value: json!(target),
                                    requires: vec![],
                                    target_ids: vec![],
                                    primary: true,
                                    await_drop: None,
                                    hint: None,
                                    confirm: Some(false),
                                }),
                            })
                        })
                        .collect();
                    zones.push(TableZone {
                        id: "target_choices".into(),
                        slot: TableSlot::Choices,
                        label: "选择目标".into(),
                        when_field: None,
                        count: None,
                        order_field: None,
                        cards,
                        drops: None,
                tokens: None,
                    });
                }
                Some(Pending::Idea { choices, .. }) => {
                    let my_ch = self
                        .players
                        .get(&viewer.viewer_id)
                        .map(|p| p.character)
                        .unwrap_or(Character::Belle);
                    let cards = choices
                        .iter()
                        .map(|code| {
                            let kind = match code.as_str() {
                                "move" => ActionKind::Move,
                                "floor" => ActionKind::Floor,
                                "shoot" => ActionKind::Shoot,
                                "punch" => ActionKind::Punch,
                                _ => ActionKind::Rob,
                            };
                            TableCard {
                    instance_id: None,
                                asset_id: kind.asset_id(my_ch),
                                alt: kind.label().into(),
                                caption: Some(kind.label().into()),
                                detail: Some(kind.detail().into()),
                                detail_placement: None,
                                face_down: false,
                                pick: Some(TablePick {
                                    action_type: "resolve_idea".into(),
                                    field: "idea".into(),
                                    value: json!(code),
                                    requires: vec![],
                                    target_ids: vec![],
                                    primary: true,
                                    await_drop: None,
                                    hint: None,
                                    confirm: Some(false),
                                }),
                            }
                        })
                        .collect();
                    zones.push(TableZone {
                        id: "idea_choices".into(),
                        slot: TableSlot::Choices,
                        label: "奇思妙想 · 选择要执行的行动".into(),
                        when_field: None,
                        count: None,
                        order_field: None,
                        cards,
                        drops: None,
                tokens: None,
                    });
                }
                _ => {}
            }
        }

        // 5. 底部本人手牌区（中弹卡不可点选，可用行动卡支持直接点选或幽灵落点选择）
        if mine && let Some(ps) = self.players.get(&viewer.viewer_id) {
            let can_play = self.stage == Stage::Schemin
                && self.active_actor().as_deref() == Some(viewer.viewer_id.as_str());
            let hand_cards: Vec<TableCard> = ps
                .hand
                .iter()
                .map(|c| {
                    let playable = can_play && c.kind.is_playable();
                    TableCard {
                        instance_id: Some(c.id.clone()),
                        asset_id: c.kind.asset_id(ps.character),
                        alt: c.kind.label().into(),
                        caption: Some(c.kind.label().into()),
                        detail: Some(c.kind.detail().into()),
                        detail_placement: None,
                        face_down: false,
                        pick: playable.then(|| TablePick {
                            action_type: "play_card".into(),
                            field: "card_id".into(),
                            value: json!(c.id),
                            requires: vec![],
                            target_ids: vec![],
                            primary: true,
                            await_drop: ghost_drop.then_some(true),
                            hint: ghost_drop.then(|| {
                                "幽灵首回合：点列车区明牌打出，或点右侧行动牌堆背面暗置打出".into()
                            }),
                            confirm: Some(true),
                        }),
                    }
                })
                .collect();
            zones.push(TableZone {
                id: "hand".into(),
                slot: TableSlot::Hand,
                label: format!("我的手牌（牌库余 {} 张）", ps.deck.len()),
                when_field: None,
                count: Some(hand_cards.len() as u32),
                order_field: None,
                cards: hand_cards,
                drops: None,
                tokens: None,
            });
        }

        StageComponent::TableScene { seats, zones }
    }
}

fn schema(
    action_type: &str,
    label: &str,
    required: &[&str],
    properties: Value,
) -> AllowedAction {
    AllowedAction {
        action_type: action_type.into(),
        label: label.into(),
        payload_schema: json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        }),
    }
}
