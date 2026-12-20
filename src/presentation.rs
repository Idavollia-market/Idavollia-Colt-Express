//! 《柯尔特快车》桌面增量演出脚本投影
//!
//! 职责：只消费引擎已经按当前查看者 `VisibilityScope` 裁剪过的 `step_events`。
//! 谋划出牌走快播，劫掠与回合事件走可跳过的分拍队列。暗牌与钱袋面额不进入脚本。

use alloc::{format, string::{String, ToString}, vec::Vec};
use plugin_sdk::{CueBuilder, PresentationBuilder, abi::*};
use serde_json::Value;

use super::state::Board;

const QUEUE_EVENTS: &[&str] = &[
    "stealin_started",
    "card_revealed",
    "player_moved",
    "player_knocked",
    "marshal_moved",
    "shotgun_punched",
    "bandit_arrested",
    "loot_robbed",
    "hostage_taken",
    "shot_fired",
    "punch_landed",
    "round_event_resolved",
    "prison_escaped",
    "partner_freed",
    "bullet_drop",
    "game_finished",
];

fn text<'a>(event: &'a GameEvent, key: &str) -> Option<&'a str> {
    event.payload.get(key).and_then(Value::as_str)
}

fn level(key: &str) -> BoardAnchor {
    BoardAnchor::custom(key)
}

fn hand_or_seat(viewer: &ViewerContext, actor: &str) -> BoardAnchor {
    if viewer.access == ViewerAccess::Player && viewer.viewer_id == actor {
        BoardAnchor::custom("hand")
    } else {
        BoardAnchor::seat(actor)
    }
}

fn narrate(asset: Option<&str>, title: Option<&str>, detail: Option<&str>) -> CueBuilder {
    let mut cue = CueBuilder::new(MotionKind::Phase).hold_ms(1100);
    if let Some(asset) = asset {
        cue = cue
            .card_asset(asset)
            .subject(MotionSubject::asset(asset, title.map(ToString::to_string)));
    }
    if let Some(title) = title {
        cue = cue.title(title);
    }
    if let Some(detail) = detail {
        cue = cue.detail(detail);
    }
    cue
}

fn fly(asset: &str, label: Option<String>, from: Option<&str>, to: Option<&str>) -> CueBuilder {
    let mut cue = CueBuilder::new(MotionKind::Move).subject(MotionSubject::asset(asset, label));
    if let Some(from) = from {
        cue = cue.from(level(from));
    }
    if let Some(to) = to {
        cue = cue.to(level(to));
    }
    cue
}

fn push_moves(builder: &mut PresentationBuilder, moves: &[Value]) {
    for step in moves {
        let asset = step.get("token_asset").and_then(Value::as_str).unwrap_or("char_ghost");
        let label = step
            .get("mover_id")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        builder.push(fly(
            asset,
            label,
            step.get("from_level").and_then(Value::as_str),
            step.get("to_level").and_then(Value::as_str),
        ));
    }
}

impl Board {
    /// 基于已裁剪的本步可见事件构造列车演出。
    pub(super) fn presentation(
        &self,
        viewer: &ViewerContext,
        step_events: &[GameEvent],
    ) -> Option<Presentation> {
        if step_events.is_empty() {
            return None;
        }
        let queued = step_events
            .iter()
            .any(|event| QUEUE_EVENTS.contains(&event.event_type.as_str()));
        let last_seq = step_events.last().map(|event| event.seq).unwrap_or(0);
        let mut builder = if queued {
            PresentationBuilder::queue(format!("{last_seq}"))
        } else {
            PresentationBuilder::new(format!("{last_seq}"))
        };

        for event in step_events {
            let actor = event.actor_id.as_deref().unwrap_or("");
            let title = text(event, "title");
            let detail = text(event, "detail");
            match event.event_type.as_str() {
                "card_played" => {
                    let asset = text(event, "card_asset").unwrap_or("back");
                    builder.push(
                        CueBuilder::new(MotionKind::Move)
                            .subject(MotionSubject::asset(asset, title.map(ToString::to_string)))
                            .from(hand_or_seat(viewer, actor))
                            .to(BoardAnchor::custom("action_stack"))
                            .face(CardFace::Up)
                            .card_asset(asset)
                            .title(title.unwrap_or("出牌"))
                            .detail(detail.unwrap_or("")),
                    );
                }
                "card_played_hidden" => {
                    builder.push(
                        CueBuilder::new(MotionKind::Move)
                            .subject(MotionSubject::asset("back", Some("暗置".into())))
                            .from(hand_or_seat(viewer, actor))
                            .to(BoardAnchor::custom("action_stack"))
                            .face(CardFace::Down)
                            .card_asset("back")
                            .title(title.unwrap_or("暗置出牌"))
                            .detail(detail.unwrap_or("背面打出")),
                    );
                }
                "player_drew" | "whiskey_drunk" => {
                    let drawn = event.payload.get("drawn").and_then(Value::as_u64).unwrap_or(0);
                    if event.event_type == "player_drew" || event.payload.get("kind").and_then(Value::as_str) == Some("normal")
                    {
                        builder.push(
                            CueBuilder::new(MotionKind::Count)
                                .to(hand_or_seat(viewer, actor))
                                .count(0, drawn as i64)
                                .title(title.unwrap_or("摸牌"))
                                .detail(detail.unwrap_or("")),
                        );
                    } else {
                        builder.push(
                            CueBuilder::new(MotionKind::Float)
                                .to(BoardAnchor::seat(actor))
                                .result(title.unwrap_or("威士忌"))
                                .title(title.unwrap_or("威士忌"))
                                .detail(detail.unwrap_or("")),
                        );
                    }
                }
                "hand_dealt" | "cards_drawn" => {
                    let count = event
                        .payload
                        .get("card_ids")
                        .and_then(Value::as_array)
                        .map(Vec::len)
                        .unwrap_or(0);
                    builder.push(
                        CueBuilder::new(MotionKind::Count)
                            .subject(MotionSubject::asset("back", Some("发牌".into())))
                            .to(hand_or_seat(viewer, actor))
                            .face(CardFace::Down)
                            .count(0, count as i64),
                    );
                }
                "bullet_received" | "purse_looted" | "purse_stolen" | "purse_bonus" => {
                    let label = if event.event_type == "bullet_received" {
                        "中弹"
                    } else {
                        "钱袋"
                    };
                    builder.push(
                        CueBuilder::new(MotionKind::Float)
                            .to(BoardAnchor::seat(actor))
                            .result(label)
                            .title(label)
                            .card_asset(if label == "钱袋" { "loot_purse" } else { "back" }),
                    );
                }
                "round_started" | "stealin_started" | "mode_selected" | "game_finished" => {
                    let heading = text(event, "round_name")
                        .or(text(event, "mode_label"))
                        .or(text(event, "summary"))
                        .unwrap_or(if event.event_type == "stealin_started" {
                            "劫掠阶段"
                        } else {
                            "阶段"
                        });
                    builder.push(narrate(text(event, "card_asset"), Some(heading), detail));
                }
                "card_revealed" | "round_event_resolved" | "partner_freed" => {
                    builder.push(narrate(text(event, "card_asset").or(text(event, "asset_id")), title, detail));
                }
                "player_moved" | "player_knocked" | "prison_escaped" | "bandit_arrested" => {
                    let asset = text(event, "token_asset").unwrap_or("char_ghost");
                    builder.push(
                        fly(
                            asset,
                            text(event, "mover_id").map(ToString::to_string),
                            text(event, "from_level"),
                            text(event, "to_level"),
                        )
                        .title(title.unwrap_or("移动"))
                        .detail(detail.unwrap_or("")),
                    );
                }
                "marshal_moved" => {
                    builder.push(
                        fly(
                            "token_sheriff",
                            Some("警长".into()),
                            text(event, "from_level"),
                            text(event, "to_level"),
                        )
                        .title(title.unwrap_or("警长移动"))
                        .detail(detail.unwrap_or("")),
                    );
                    if let Some(moves) = event.payload.get("chased_moves").and_then(Value::as_array) {
                        push_moves(&mut builder, moves);
                    }
                }
                "shotgun_punched" => {
                    builder.push(
                        fly(
                            "card_rider_shotgun",
                            Some("守卫".into()),
                            text(event, "from_level"),
                            text(event, "to_level"),
                        )
                        .card_asset("card_rider_shotgun")
                        .title(title.unwrap_or("守卫被击飞"))
                        .detail(detail.unwrap_or(""))
                        .hold_ms(900),
                    );
                }
                "loot_robbed" | "hostage_taken" | "bullet_drop" => {
                    let asset = text(event, "card_asset").unwrap_or(if event.event_type == "hostage_taken" {
                        "hostage_banker"
                    } else {
                        "loot_purse"
                    });
                    let label = text(event, "loot").or(text(event, "hostage")).unwrap_or("战利品");
                    builder.push(
                        CueBuilder::new(MotionKind::Split)
                            .subject(MotionSubject::stack_item(Some(asset.into()), Some(label.into()), Some(1)))
                            .from(level(text(event, "from_level").unwrap_or("c0_in")))
                            .to(BoardAnchor::seat(actor))
                            .card_asset(asset)
                            .title(title.unwrap_or(label))
                            .detail(detail.unwrap_or(label))
                            .hold_ms(800),
                    );
                }
                "shot_fired" | "punch_landed" => {
                    builder.push(
                        CueBuilder::new(MotionKind::Highlight)
                            .to(BoardAnchor::seat(actor))
                            .title(title.unwrap_or("攻击"))
                            .detail(detail.unwrap_or(""))
                            .hold_ms(700),
                    );
                    if let Some(victim) = text(event, "victim_id") {
                        builder.push(
                            CueBuilder::new(MotionKind::Highlight).to(BoardAnchor::seat(victim)),
                        );
                    }
                    if let Some(moves) = event.payload.get("knockbacks").and_then(Value::as_array) {
                        push_moves(&mut builder, moves);
                    }
                }
                _ => {}
            }
            builder.next_group();
        }
        builder.build()
    }
}
