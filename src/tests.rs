//! 柯尔特快车全模式、角色能力、双扩展结算、同种子确定性与零泄密单元测试

use alloc::{format, string::String, vec, vec::Vec};
use plugin_sdk::{AtpPlugin, PluginRng, abi::*};
use serde_json::{Value, json};

use crate::{
    ColtExpress,
    cards::{ActionKind, Character, GameMode, HostageKind, LootKind, MarshalGoalKind, TurnSlot},
    state::{Board, Floor, Location, LootItem, Pending, PlayedEntry, Stage, ZoneKind, loc_key},
};

struct TestRng(u64);

impl PluginRng for TestRng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0
    }
}

fn make_players(n: u32) -> Vec<RoomPlayer> {
    let mut players: Vec<RoomPlayer> = (1..=n)
        .map(|seat| RoomPlayer {
            id: format!("p{seat}"),
            seat_no: seat,
            display_name: format!("牛仔{seat}"),
            player_type: PlayerType::Ai,
        })
        .collect();
    // 附带 GM 席位测试开局清洗逻辑
    players.push(RoomPlayer {
        id: "gm".into(),
        seat_no: n + 1,
        display_name: "主持".into(),
        player_type: PlayerType::Gm,
    });
    players
}

fn play_full_game(n: u32, mode: &str, seed: u64) -> (Value, usize, VictoryResult) {
    let plugin = ColtExpress;
    let mut rng = TestRng(seed);
    let init = plugin
        .init_game(
            InitGameInput {
                room_id: "r1".into(),
                players: make_players(n),
                config: json!({"mode":mode}),
                rng_seed: seed,
            },
            &mut rng,
        )
        .expect("init_game 应成功");
    let mut state = init.state;

    assert!(
        plugin
            .query_agent_context(QueryAgentContextInput {
                state: state.clone(),
                viewer: ViewerContext {
                    viewer_id: "p1".into(),
                    role_id: None,
                    team_id: None,
                    access: ViewerAccess::Player
                },
                query: AgentQuery::Describe,
            })
            .unwrap()
            .is_none()
    );

    assert_eq!(state.phase.name, "schemin");
    let mut turns = 0usize;
    loop {
        if let Some(v) = plugin
            .check_victory(CheckVictoryInput {
                state: state.data.clone(),
            })
            .expect("check_victory")
        {
            return (state.data, turns, v);
        }
        assert!(turns < 900, "{n} 人 {mode} 模式超出 900 步上限");
        let board: Board = serde_json::from_value(state.data.clone()).unwrap();
        let active = board.active_actor().expect("非终局应有行动者");

        // 校验每个玩家与观众视图的零泄密不变量
        assert_zero_leak(&plugin, &state, n);

        let fb = plugin
            .get_fallback_action(FallbackActionInput {
                state: state.clone(),
                actor_id: active.clone(),
            })
            .expect("fallback")
            .expect("当前行动者必有兜底动作");
        let val = plugin
            .validate_action(ValidateActionInput {
                state: state.data.clone(),
                actor_id: active.clone(),
                action: fb.clone(),
            })
            .expect("validate");
        assert!(
            matches!(val, ValidationResult::Valid),
            "兜底动作必须合法: {val:?}"
        );

        let step = plugin
            .apply_action(
                ApplyActionInput {
                    state,
                    actor_id: active,
                    action: fb,
                },
                &mut rng,
            )
            .expect("apply_action");
        state = step.state;
        turns += 1;
    }
}

fn collect_stage_components<'a>(node: &'a LayoutNode, out: &mut Vec<&'a StageComponent>) {
    match node {
        LayoutNode::Item { content, .. } => out.push(content),
        LayoutNode::Row { children, .. } | LayoutNode::Column { children, .. } => {
            assert!(!children.is_empty(), "布局容器不得为空");
            for child in children {
                collect_stage_components(child, out);
            }
        }
    }
}

fn stage_components(directives: &[UiDirective]) -> Vec<&StageComponent> {
    let mut out = Vec::new();
    for directive in directives {
        if let UiDirective::Layout { root } = directive {
            collect_stage_components(root, &mut out);
        }
    }
    out
}

fn assert_zero_leak(plugin: &ColtExpress, state: &PluginState, n: u32) {
    let board: Board = serde_json::from_value(state.data.clone()).unwrap();
    if board.stage == Stage::Over {
        return;
    }
    // 普通观战者必须收到空对象 private_state
    let spec = plugin
        .project_view(ProjectViewInput {
            state: state.clone(),
            viewer: ViewerContext {
                viewer_id: "spectator".into(),
                role_id: None,
                team_id: None,
                access: ViewerAccess::Spectator,
            },
        })
        .expect("spectator view");
    assert_eq!(spec.private_state, json!({}));
    assert!(spec.allowed_actions.is_empty());
    assert_eq!(
        spec.ui_directives
            .iter()
            .filter(|d| matches!(d, UiDirective::Layout { .. }))
            .count(),
        1
    );
    let spec_stage = stage_components(&spec.ui_directives);
    assert!(spec_stage.iter().any(|c| matches!(c, StageComponent::SandboxPanel)));
    let train = spec_stage.iter().find_map(|c| match c {
        StageComponent::TableScene { zones, .. } => zones.iter().find(|zone| zone.id == "train"),
        _ => None,
    }).expect("沙盒不可用时，普通观战的标准牌桌仍须呈现列车");
    assert_eq!(train.slot, TableSlot::Center);
    assert_eq!(train.cards.len(), board.num_cars);
    for (index, car) in train.cards.iter().enumerate() {
        let zone = ZoneKind::Car(index);
        assert_eq!(car.asset_id, board.car_asset(zone));
        assert_eq!(car.alt, board.car_label(zone));
    }
    assert!(!serde_json::to_string(&spec.ui_directives).unwrap().contains("target_selector"));
    assert!(!serde_json::to_string(&spec.ui_directives).unwrap().contains("center_note"));
    assert!(spec.public_state.get("hand").is_none());
    assert!(spec.public_state.get("purse_values").is_none());
    assert!(spec.public_state.get("marshal_goals").is_none());
    if let Some(stack) = spec.public_state.get("action_stack").and_then(Value::as_array) {
        for entry in stack {
            if entry.get("hidden") == Some(&json!(true)) {
                assert!(entry.get("action").is_none());
                assert!(entry.get("action_code").is_none());
                assert!(entry.get("action_label").is_none());
            }
        }
    }

    let pub_str = serde_json::to_string(&spec.public_state).unwrap();
    for i in 1..=n {
        let pid = format!("p{i}");
        let view = plugin
            .project_view(ProjectViewInput {
                state: state.clone(),
                viewer: ViewerContext {
                    viewer_id: pid.clone(),
                    role_id: Some("outlaw".into()),
                    team_id: None,
                    access: ViewerAccess::Player,
                },
            })
            .expect("player view");
        assert!(
            stage_components(&view.ui_directives)
                .iter()
                .any(|c| matches!(c, StageComponent::SandboxPanel))
        );
        let view_str = serde_json::to_string(&view).unwrap();
        if let Some(ps) = board.players.get(&pid) {
            for card in &ps.hand {
                assert!(
                    !pub_str.contains(&card.id),
                    "公开状态泄露了手牌编号 {}",
                    card.id
                );
            }
        }
        // 其他人的手牌编号不得出现在当前查看者视图中
        for (other_id, ops) in &board.players {
            if other_id != &pid {
                for card in &ops.hand {
                    assert!(
                        !view_str.contains(&card.id),
                        "{pid} 视图泄露了 {other_id} 的手牌 {}",
                        card.id
                    );
                }
            }
        }
    }
}

#[test]
fn room_modes_are_checked_before_dealing() {
    let open = |config| ColtExpress.init_game(
        InitGameInput {
            room_id: "room".into(),
            players: make_players(2),
            config,
            rng_seed: 9,
        },
        &mut TestRng(9),
    );
    for invalid in [json!({"mode":"other"}), json!({"mode":false})] {
        assert!(open(invalid).is_err());
    }
    let schema: Value = serde_json::from_str(include_str!("../config_schema.json")).unwrap();
    let result = open(json!({})).unwrap();
    let board: Board = serde_json::from_value(result.state.data).unwrap();
    assert_eq!(schema["properties"]["mode"]["default"], board.mode.code());
    let selected = result.events.iter().find(|e| e.event_type == "mode_selected").unwrap();
    assert_eq!(selected.actor_id, None);
    for entry in schema["properties"]["mode"]["oneOf"].as_array().unwrap() {
        let result = open(json!({"mode":entry["const"]})).unwrap();
        let board: Board = serde_json::from_value(result.state.data).unwrap();
        assert_eq!(entry["const"], board.mode.code());
        assert_eq!(board.stage, Stage::Schemin);
    }
}

#[test]
fn private_hand_kinds_match_the_public_rulebook() {
    use crate::cards::{BulletWound, build_bandit_deck, build_marshal_deck};
    let rules = include_str!("../prompts/system_base.j2");
    let mut id = 0;
    let mut kinds = vec![ActionKind::Bullet { shooter: None, wound: BulletWound::Normal }];
    for mode in [GameMode::Base, GameMode::Full] {
        kinds.extend(build_bandit_deck(mode, &mut id).into_iter().map(|card| card.kind));
    }
    kinds.extend(build_marshal_deck(GameMode::Full, &mut id).into_iter().map(|card| card.kind));
    for kind in kinds {
        assert!(rules.contains(&format!("{} {}", kind.hand_kind(), kind.code())));
    }
}

#[test]
fn all_modes_complete_for_min_and_max_players() {
    for mode in ["base", "stagecoach", "marshal", "full"] {
        for players in [2u32, 4, 7] {
            let (_, turns, victory) = play_full_game(players, mode, 42 + players as u64);
            assert!(
                !victory.winner_ids.is_empty(),
                "{players}人 {mode} 模式应产生胜者"
            );
            assert!(
                turns < 850,
                "{players}人 {mode} 模式步数 {turns} 需低于 900 上限"
            );
        }
    }
}

#[test]
fn same_seed_is_deterministic() {
    let (s1, t1, v1) = play_full_game(5, "full", 2026);
    let (s2, t2, v2) = play_full_game(5, "full", 2026);
    assert_eq!(t1, t2);
    assert_eq!(v1, v2);
    assert_eq!(s1, s2);
}

#[test]
fn character_powers_and_expansions_work() {
    let seats: Vec<PlayerSeatView> = (1..=4)
        .map(|i| PlayerSeatView {
            actor_id: format!("p{i}"),
            seat_no: i,
            display_name: format!("P{i}"),
        })
        .collect();
    let mut rng = TestRng(7);
    let mut events = Vec::new();
    let mut board = Board::new("test".into(), seats, GameMode::Full, &mut rng, &mut events);

    // 验证 Doc 抓 7 张、其他人抓 6 张
    for ps in board.players.values() {
        if ps.character == Character::Doc {
            assert_eq!(ps.hand.len(), 7);
        } else {
            assert_eq!(ps.hand.len(), 6);
        }
    }

    // 定制角色验证贝尔护体、图科穿层、梅斜移、夏安抢袋、姜戈击退与警长逮捕
    board.players.get_mut("p1").unwrap().character = Character::Tuco;
    board.players.get_mut("p2").unwrap().character = Character::Belle;
    board.players.get_mut("p3").unwrap().character = Character::Mei;
    board.players.get_mut("p4").unwrap().character = Character::Marshal;
    board.marshal_player_id = Some("p4".into());

    let car1_in = Location {
        zone: ZoneKind::Car(1),
        floor: Floor::Inside,
    };
    let car1_rf = Location {
        zone: ZoneKind::Car(1),
        floor: Floor::Roof,
    };
    board.players.get_mut("p1").unwrap().location = car1_in;
    board.players.get_mut("p2").unwrap().location = car1_rf;
    board.players.get_mut("p3").unwrap().location = car1_rf;

    // 图科在 1 号车内可以穿顶射击 1 号车顶，但因贝尔护体，有 p3 在场时只能打 p3
    let tuco_targets = board.valid_shoot_targets("p1", &board.players["p1"]);
    assert_eq!(tuco_targets, vec![String::from("p3")]);

    // 梅在 1 号车顶执行上下层，可以斜向去 0 号车内和 2 号车内
    let mei_floors = board.valid_floor_moves(&board.players["p3"]);
    assert!(mei_floors.iter().any(|d| d.location == Location { zone: ZoneKind::Car(0), floor: Floor::Inside }));
    assert!(mei_floors.iter().any(|d| d.location == Location { zone: ZoneKind::Car(2), floor: Floor::Inside }));

    // 霰弹枪守卫守在驿马车顶时，阻止普通匪徒从驿马车顶直接下到驿马车厢
    board.shotgun_loc = Some(Location {
        zone: ZoneKind::Stagecoach,
        floor: Floor::Roof,
    });
    board.players.get_mut("p1").unwrap().location = Location {
        zone: ZoneKind::Stagecoach,
        floor: Floor::Roof,
    };
    let blocked = board.valid_floor_moves(&board.players["p1"]);
    assert!(blocked.is_empty(), "霰弹枪守卫应阻止直接进入驿马车厢");

    // 拳击将霰弹枪守卫打飞至并排火车顶后，即可顺利进入驿马车厢
    board.resolve_action_kind("p1", ActionKind::Punch, &mut rng, &mut events);
    assert_eq!(
        board.shotgun_loc,
        Some(Location {
            zone: ZoneKind::Car(board.stagecoach_pos),
            floor: Floor::Roof
        })
    );
    let unblocked = board.valid_floor_moves(&board.players["p1"]);
    assert_eq!(unblocked.len(), 1);

    // 驿马车内绑架人质 + 夏安拳击偷钱袋
    board.players.get_mut("p1").unwrap().location = Location {
        zone: ZoneKind::Stagecoach,
        floor: Floor::Inside,
    };
    board.stagecoach_hostages = vec![HostageKind::Banker];
    board.map_loot.insert(loc_key(Location { zone: ZoneKind::Stagecoach, floor: Floor::Inside }), vec![]);
    board.resolve_action_kind("p1", ActionKind::Rob, &mut rng, &mut events);
    assert_eq!(board.players["p1"].hostages, vec![HostageKind::Banker]);
    assert!(
        events.iter().any(|event| {
            event.event_type == "hostage_taken"
                && event.payload["detail"].as_str().unwrap_or("").contains("绑架")
                && event.payload["from_level"] == json!("sc_in")
        }),
        "唯一可拿的人质应自动结算并写入公开演出事件"
    );

    // 夏安拳击偷袋测试
    board.players.get_mut("p1").unwrap().character = Character::Cheyenne;
    board.players.get_mut("p1").unwrap().location = car1_in;
    board.players.get_mut("p3").unwrap().location = car1_in;
    board.players.get_mut("p3").unwrap().loot = vec![LootItem {
        id: "lp999".into(),
        kind: LootKind::Purse(500),
    }];
    let before_purses = board.players["p1"].purse_count();
    board.apply_targets("p1", crate::state::TargetMode::Punch, &[String::from("p3")], &mut rng, &mut events);
    assert_eq!(board.players["p1"].purse_count(), before_purses + 1);

    // 警长逮捕 p3 进入囚车并达成 4 目标判定
    board.players.get_mut("p4").unwrap().location = car1_in;
    board.players.get_mut("p3").unwrap().location = car1_in;
    board.apply_targets("p4", crate::state::TargetMode::MarshalArrest, &[String::from("p3")], &mut rng, &mut events);
    assert!(board.players["p3"].imprisoned);
    assert!(board.players["p3"].wanted_captured);
    assert_eq!(board.players["p4"].captured_wanteds, 1);

    board.marshal_goals = vec![
        MarshalGoalKind::CaptureBandit(Character::Mei),
        MarshalGoalKind::NeverPunched,
        MarshalGoalKind::AtMostOneShot,
        MarshalGoalKind::ProtectStrongbox,
        MarshalGoalKind::ProtectMailBag,
    ];
    assert!(board.marshal_goals_completed() >= 4);
}

#[test]
fn stealin_waits_for_a_move_choice() {
    let seats: Vec<PlayerSeatView> = (1..=2)
        .map(|i| PlayerSeatView {
            actor_id: format!("p{i}"),
            seat_no: i,
            display_name: format!("P{i}"),
        })
        .collect();
    let mut rng = TestRng(11);
    let mut events = Vec::new();
    let mut board = Board::new("test".into(), seats, GameMode::Base, &mut rng, &mut events);
    let origin = Location {
        zone: ZoneKind::Car(2),
        floor: Floor::Inside,
    };
    board.players.get_mut("p1").unwrap().location = origin;
    board.stage = Stage::Stealin;
    board.resolve_cursor = 0;
    board.action_stack = vec![PlayedEntry {
        actor_id: "p1".into(),
        card_id: "c-move".into(),
        kind: ActionKind::Move,
        face_down: false,
        revealed: false,
    }];

    board.step_stealin(&mut rng, &mut events);

    assert_eq!(board.players["p1"].location, origin, "未选择前不能自动移动");
    let Some(Pending::Move { actor_id, dests, .. }) = &board.pending else {
        panic!("车厢内前后都走得通时必须询问");
    };
    assert_eq!(actor_id, "p1");
    assert!(dests.len() >= 2, "应同时给出前后两个落点");

    let plugin = ColtExpress;
    let state = PluginState {
        phase: board.phase(),
        data: serde_json::to_value(&board).unwrap(),
        identities: Default::default(),
    };
    let chosen = dests[0].code.clone();
    let step = plugin
        .apply_action(
            ApplyActionInput {
                state,
                actor_id: "p1".into(),
                action: GameAction {
                    action_type: "resolve_move".into(),
                    payload: json!({ "dest": chosen }),
                    expected_phase_seq: None,
                    client_req_id: None,
                },
            },
            &mut rng,
        )
        .expect("选择落点应成功");
    let after: Board = serde_json::from_value(step.state.data).unwrap();
    assert_ne!(after.players["p1"].location, origin, "点选落点后才移动");
    let moved = step
        .events
        .iter()
        .find(|event| event.event_type == "player_moved")
        .expect("移动应留下公开锚点");
    assert!(moved.payload["from_level"].is_string());
    assert!(moved.payload["to_level"].is_string());
    assert!(moved.payload["token_asset"].is_string());
}

#[test]
fn presentation_hides_face_down_cards_and_purse_values() {
    let seats: Vec<PlayerSeatView> = (1..=2)
        .map(|i| PlayerSeatView {
            actor_id: format!("p{i}"),
            seat_no: i,
            display_name: format!("P{i}"),
        })
        .collect();
    let mut rng = TestRng(19);
    let mut events = Vec::new();
    let mut board = Board::new("test".into(), seats, GameMode::Base, &mut rng, &mut events);
    board.players.get_mut("p1").unwrap().character = Character::Ghost;
    board.round_deck[0].slots = vec![TurnSlot::Normal, TurnSlot::Normal];
    board.stage = Stage::Schemin;
    board.slot_idx = 0;
    board.turn_in_slot = 0;
    board.first_seat_idx = 0;
    let card = board.players["p1"]
        .hand
        .iter()
        .find(|card| card.kind.is_playable())
        .expect("幽灵应有可打出的牌")
        .clone();
    let secret_code = card.kind.code();
    let card_id = card.id.clone();
    let plugin = ColtExpress;
    let state = PluginState {
        phase: board.phase(),
        data: serde_json::to_value(&board).unwrap(),
        identities: Default::default(),
    };
    let view = plugin.project_view(ProjectViewInput {
        state: state.clone(),
        viewer: ViewerContext {
            viewer_id: "p1".into(),
            role_id: None,
            team_id: None,
            access: ViewerAccess::Player,
        },
    }).unwrap();
    let (zones, actions) = stage_components(&view.ui_directives).into_iter().find_map(|component| match component {
        StageComponent::TableScene { zones, actions, .. } => Some((zones, actions)),
        _ => None,
    }).unwrap();
    assert!(zones.iter().flat_map(|z| &z.cards).any(|c| c.instance_id.as_ref() == Some(&card_id)));
    for (kind, zone) in [("play_card","train"),("play_hidden","action_stack")] {
        let entry = actions.iter().find(|a| a.action_type == kind).unwrap();
        assert!(entry.bindings.iter().any(|b| b.assign.contains_key("card_id")));
        assert!(entry.bindings.iter().any(|b| matches!(&b.source, TableSource::Zone { id: Some(id) } if id == zone)));
    }
    let step = plugin
        .apply_action(
            ApplyActionInput {
                state,
                actor_id: "p1".into(),
                action: GameAction {
                    action_type: "play_hidden".into(),
                    payload: json!({ "card_id": card_id }),
                    expected_phase_seq: None,
                    client_req_id: None,
                },
            },
            &mut rng,
        )
        .expect("幽灵暗置应成功");
    let hidden = step
        .events
        .iter()
        .find(|event| event.event_type == "card_played_hidden")
        .expect("应产生暗置事件");
    assert!(hidden.payload.get("action_code").is_none());
    assert!(hidden.payload.get("action_label").is_none());
    assert_eq!(hidden.payload["card_asset"], json!("back"));
    assert!(!serde_json::to_string(&hidden.payload).unwrap().contains(&card_id));

    let mut script_events = step
        .events
        .iter()
        .enumerate()
        .map(|(index, event)| GameEvent {
            seq: index as u64 + 1,
            event_type: event.event_type.clone(),
            actor_id: event.actor_id.clone(),
            payload: event.payload.clone(),
            visibility: event.visibility.clone(),
            created_at_ms: 0,
        })
        .collect::<Vec<_>>();
    script_events.push(GameEvent {
        seq: 90,
        event_type: "purse_looted".into(),
        actor_id: Some("p1".into()),
        payload: json!({ "value": 450, "card_id": card_id }),
        visibility: VisibilityScope::Players { targets: vec!["p1".into()] },
        created_at_ms: 0,
    });
    script_events.push(GameEvent {
        seq: 91,
        event_type: "cards_drawn".into(),
        actor_id: Some("p1".into()),
        payload: json!({ "card_ids": [card_id.clone()] }),
        visibility: VisibilityScope::Players { targets: vec!["p1".into()] },
        created_at_ms: 0,
    });
    let state = step.state.clone();
    let after: Board = serde_json::from_value(state.data.clone()).unwrap();
    let script = plugin
        .project_presentation(ProjectPresentationInput {
            state,
            viewer: ViewerContext {
                viewer_id: "spectator".into(),
                role_id: None,
                team_id: None,
                access: ViewerAccess::Spectator,
            },
            step_events: script_events,
        })
        .expect("演出投影")
        .expect("暗置出牌应生成演出");
    let text = serde_json::to_string(&script).unwrap();
    assert!(!text.contains(&card_id), "演出脚本不得携带牌编号");
    assert!(!text.contains(secret_code), "暗牌面不得进入演出脚本");
    assert!(!text.contains("450"), "钱袋面额不得进入演出脚本");
    assert!(text.contains("back"));
    assert!(text.contains("action_stack"));
    assert!(!after.players["p1"].hand.iter().any(|item| item.id == card_id));
}

#[test]
fn projected_view_is_compact_and_parity_complete() {
    let plugin = ColtExpress;
    let mut rng = TestRng(31);
    let init = plugin
        .init_game(
            InitGameInput {
                room_id: "r-compact".into(),
                players: make_players(4),
                config: json!({"mode":"full"}),
                rng_seed: 31,
            },
            &mut rng,
        )
        .expect("init_game");

    let mut board: Board = serde_json::from_value(init.state.data.clone()).unwrap();
    let marshal_id = board
        .marshal_player_id
        .clone()
        .expect("full 模式必有警长玩家");
    let bandit_id = board
        .seats
        .iter()
        .find(|s| s.actor_id != marshal_id)
        .unwrap()
        .actor_id
        .clone();
    board.marshal_goals = vec![
        MarshalGoalKind::CaptureBandit(board.players[&bandit_id].character),
        MarshalGoalKind::ProtectStrongbox,
        MarshalGoalKind::ProtectMailBag,
        MarshalGoalKind::FireFourShots,
        MarshalGoalKind::NeverPunched,
    ];

    let state = PluginState {
        phase: board.phase(),
        data: serde_json::to_value(&board).unwrap(),
        identities: init.state.identities.clone(),
    };
    let marshal_view = plugin
        .project_view(ProjectViewInput {
            state: state.clone(),
            viewer: ViewerContext {
                viewer_id: marshal_id.clone(),
                role_id: Some("outlaw".into()),
                team_id: None,
                access: ViewerAccess::Player,
            },
        })
        .expect("marshal view");

    let pub_obj = marshal_view.public_state.as_object().unwrap();
    for forbidden in [
        "catalog",
        "stage",
        "round_index",
        "mode_label",
        "round_name",
        "slot_label",
        "pending",
        "action_stack",
        "npc_marshal_car",
    ] {
        assert!(!pub_obj.contains_key(forbidden), "常规谋划阶段不应含 {forbidden}");
    }
    assert_eq!(pub_obj.get("slot_index"), Some(&json!(0)));
    assert!(pub_obj.get("round_cards").and_then(Value::as_array).is_some_and(|a| a.len() == 1));
    assert!(pub_obj.get("round_slots").and_then(Value::as_array).is_some_and(|a| !a.is_empty()));
    assert!(pub_obj["map_loot"]["sc_hostages"].get("top").is_some());
    assert!(pub_obj["map_loot"]["sc_hostages"].get("top_asset").is_none());

    let seats = pub_obj["seats"].as_array().unwrap();
    for seat in seats {
        let map = seat.as_object().unwrap();
        assert!(map.contains_key("loc"));
        for forbidden in [
            "portrait",
            "character_name",
            "location",
            "location_key",
            "imprisoned",
            "partner_freed",
            "wanted_captured",
            "wound_no_rob",
            "wound_no_punch",
            "final_score",
        ] {
            assert!(!map.contains_key(forbidden), "常态席位不应含冗余/默认键 {forbidden}");
        }
    }

    let priv_obj = marshal_view.private_state.as_object().unwrap();
    for forbidden in [
        "terms",
        "character_code",
        "hidden_purse_total",
        "discard_count",
        "purse_values",
        "whiskey_normal",
        "whiskey_old",
    ] {
        assert!(!priv_obj.contains_key(forbidden), "私有状态不应含冗余/空壳键 {forbidden}");
    }
    let hand = priv_obj["hand"].as_array().unwrap();
    assert!(!hand.is_empty());
    assert!(hand[0].get("playable").is_none());
    for (entry, card) in hand.iter().zip(&board.players[&marshal_id].hand) {
        assert_eq!(entry["kind"], json!(card.kind.hand_kind()));
        assert_eq!(entry["card_id"], json!(card.id));
    }
    let goals = priv_obj["marshal_goals"].as_array().unwrap();
    assert_eq!(goals.len(), 5);
    assert_eq!(goals[0]["kind"], json!("capture_bandit"));
    assert_eq!(goals[0]["target_id"], json!(bandit_id));
    assert!(goals[0]["done"].is_boolean());
    assert_eq!(goals[1]["kind"], json!("protect_strongbox"));

    // 3. 验证伤势、解救同伴、警长通缉计数与劫掠阶段游标/击退目标对等呈现
    board.players.get_mut(&bandit_id).unwrap().wound_no_rob = true;
    board.players.get_mut(&bandit_id).unwrap().partner_freed = true;
    board.players.get_mut(&marshal_id).unwrap().captured_wanteds = 1;
    board.stage = Stage::Stealin;
    board.resolve_cursor = 1;
    board.action_stack = vec![
        PlayedEntry {
            actor_id: bandit_id.clone(),
            card_id: "c-test-1".into(),
            kind: ActionKind::Punch,
            face_down: false,
            revealed: true,
        },
        PlayedEntry {
            actor_id: marshal_id.clone(),
            card_id: "c-test-2".into(),
            kind: ActionKind::MarshalShoot,
            face_down: true,
            revealed: false,
        },
    ];
    board.pending = Some(Pending::Move {
        actor_id: bandit_id.clone(),
        mode: crate::state::MoveMode::PunchKnockback,
        victim_id: Some(marshal_id.clone()),
        dests: board.valid_knockback_dests(Location {
            zone: ZoneKind::Car(1),
            floor: Floor::Inside,
        }),
    });
    let stealin_state = PluginState {
        phase: board.phase(),
        data: serde_json::to_value(&board).unwrap(),
        identities: init.state.identities,
    };
    let stealin_view = plugin
        .project_view(ProjectViewInput {
            state: stealin_state,
            viewer: ViewerContext {
                viewer_id: bandit_id.clone(),
                role_id: Some("outlaw".into()),
                team_id: None,
                access: ViewerAccess::Player,
            },
        })
        .expect("stealin view");
    assert_eq!(stealin_view.public_state["resolve_index"], json!(0));
    assert_eq!(stealin_view.public_state["pending"]["victim_id"], json!(marshal_id));
    assert!(
        stealin_view.public_state["pending"]["dests"]
            .as_array()
            .unwrap()
            .iter()
            .all(Value::is_string)
    );
    let stack = stealin_view.public_state["action_stack"].as_array().unwrap();
    assert_eq!(stack[0], json!({ "actor_id": bandit_id, "action": "punch" }));
    assert_eq!(stack[1], json!({ "actor_id": marshal_id, "hidden": true }));
    let b_seat = stealin_view.public_state["seats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["actor_id"] == json!(bandit_id))
        .unwrap();
    assert_eq!(b_seat["wound_no_rob"], json!(true));
    assert_eq!(b_seat["partner_freed"], json!(true));
    let m_seat = stealin_view.public_state["seats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["actor_id"] == json!(marshal_id))
        .unwrap();
    assert_eq!(m_seat["captured_wanteds"], json!(1));
    let move_action = stealin_view
        .allowed_actions
        .iter()
        .find(|a| a.action_type == "resolve_move")
        .expect("击退决策应提供 resolve_move");
    let dest_opts = move_action.payload_schema["properties"]["dest"]["oneOf"]
        .as_array()
        .expect("resolve_move 应包含带标题的 oneOf 选项");
    assert!(!dest_opts.is_empty());
    assert!(dest_opts[0]["title"].as_str().is_some_and(|t| !t.is_empty()));
}
