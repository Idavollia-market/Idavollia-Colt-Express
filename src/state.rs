//! 柯尔特快车权威状态机、列车拓扑与双扩展结算引擎
//!
//! 职责：
//!   1. 维护整场 5 轮对局的列车、驿马车、囚车、战利品、手牌与行动牌堆状态。
//!   2. 严格按谋划（Schemin'）与劫掠（Stealin'）两阶段推进结算，实现 7 位匪徒与警长的全部专属能力。
//!   3. 所有私有牌面与隐藏钱袋金额仅在私密事件与私有投影中按权分发，确保物理级零泄密。

use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use plugin_sdk::{PluginRng, abi::*};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::cards::{
    ActionKind, BulletWound, Card, Character, GameMode, HostageKind, LootKind, MarshalGoalKind,
    RoundCard, RoundEvent, TurnSlot, build_bandit_deck, build_marshal_deck, build_round_deck,
    shuffle,
};

/// 牌局所处大阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// 谋划阶段：按回合牌槽位轮流出牌或摸牌。
    Schemin,
    /// 劫掠阶段：按出牌顺序逐张翻开并结算行动。
    Stealin,
    /// 5 轮结束终局计分。
    Over,
}

impl Stage {
    /// 协议阶段标识（对应 `ui_schema.json` 的 `phase_labels`）。
    pub const fn id(self) -> &'static str {
        match self {
            Self::Schemin => "schemin",
            Self::Stealin => "stealin",
            Self::Over => "over",
        }
    }
}

/// 列车或并行驿马车区域。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneKind {
    /// 列车第 `n` 节：`0` 为车头，`1..=num_wagons` 为客车厢，末端若有则为囚车。
    Car(usize),
    /// 《车马飞渡》并行驿马车。
    Stagecoach,
}

/// 楼层：车厢内部或车顶。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Floor {
    Inside,
    Roof,
}

impl Floor {
    /// 楼层中文简称。
    pub const fn label(self) -> &'static str {
        match self {
            Self::Inside => "内",
            Self::Roof => "顶",
        }
    }

    /// 切换另一楼层。
    pub const fn flip(self) -> Self {
        match self {
            Self::Inside => Self::Roof,
            Self::Roof => Self::Inside,
        }
    }
}

/// 角色或守卫在列车/驿马车上的精确坐标。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Location {
    pub zone: ZoneKind,
    pub floor: Floor,
}

/// 地图上或玩家持有的单件战利品实例。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LootItem {
    pub id: String,
    pub kind: LootKind,
}

/// 谋划阶段压入公共牌堆的一条行动记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayedEntry {
    pub actor_id: String,
    pub card_id: String,
    pub kind: ActionKind,
    pub face_down: bool,
    pub revealed: bool,
}

/// 单名玩家（匪徒或警长）的权威状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerState {
    pub character: Character,
    pub location: Location,
    pub imprisoned: bool,
    pub partner_freed: bool,
    pub hand: Vec<Card>,
    pub deck: Vec<Card>,
    pub discard: Vec<Card>,
    pub bullets_left: u32,
    pub bullets_fired: u32,
    pub loot: Vec<LootItem>,
    pub hostages: Vec<HostageKind>,
    pub whiskey_normal: u32,
    pub whiskey_old: u32,
    pub wanted_captured: bool,
    pub captured_wanteds: u32,
    pub times_punched: u32,
    pub times_shot: u32,
    pub wound_no_rob: bool,
    pub wound_no_punch: bool,
    pub extra_play_pending: bool,
}

impl PlayerState {
    /// 私有真实钱袋总价值（仅本人与终局可见）。
    pub fn hidden_purse_total(&self) -> u32 {
        self.loot
            .iter()
            .filter_map(|item| match item.kind {
                LootKind::Purse(v) => Some(v),
                _ => None,
            })
            .sum()
    }

    /// 持有钱袋数量（公开可知）。
    pub fn purse_count(&self) -> u32 {
        self.loot
            .iter()
            .filter(|item| matches!(item.kind, LootKind::Purse(_)))
            .count() as u32
    }

    /// 持有宝石数量（公开可知）。
    pub fn jewel_count(&self) -> u32 {
        self.loot
            .iter()
            .filter(|item| matches!(item.kind, LootKind::Jewel))
            .count() as u32
    }

    /// 持有保险箱数量（公开可知）。
    pub fn strongbox_count(&self) -> u32 {
        self.loot
            .iter()
            .filter(|item| matches!(item.kind, LootKind::Strongbox))
            .count() as u32
    }

    /// 公开可知的明面战利品价值（不含钱袋与人质终局加成）。
    pub fn public_wealth(&self) -> u32 {
        let base: u32 = self.loot.iter().map(|i| i.kind.public_value()).sum();
        let hostage_base: u32 = self.hostages.iter().map(|h| h.base_value()).sum();
        base + hostage_base
    }

    /// 统计手中中弹卡张数。
    pub fn bullet_cards_in_hand(&self) -> u32 {
        self.hand.iter().filter(|c| !c.kind.is_playable()).count() as u32
    }
}

/// 劫掠阶段需要玩家选择的移动落点选项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestOption {
    pub code: String,
    pub location: Location,
    pub label: String,
    pub asset_id: String,
    pub detail: String,
}

/// 劫掠阶段可拾取的战利品或人质选项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RobOption {
    pub code: String,
    pub label: String,
    pub asset_id: String,
    pub detail: String,
    /// `Some(idx)` 表示对应地图战利品列表下标；`None` 表示绑架驿马车人质。
    pub loot_index: Option<usize>,
    pub hostage: Option<HostageKind>,
}

/// 劫掠阶段需要选人的目标模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetMode {
    Shoot,
    Punch,
    MarshalShoot,
    MarshalArrest,
}

pub(crate) fn move_mode_tag(mode: MoveMode) -> &'static str {
    match mode {
        MoveMode::BanditMove => "bandit",
        MoveMode::BanditRide => "ride",
        MoveMode::NpcMarshalMove => "npc",
        MoveMode::MarshalMove => "marshal",
        MoveMode::PunchKnockback => "knock",
    }
}

pub(crate) fn target_mode_tag(mode: TargetMode) -> &'static str {
    match mode {
        TargetMode::Shoot => "shoot",
        TargetMode::Punch => "punch",
        TargetMode::MarshalShoot => "marshal_shoot",
        TargetMode::MarshalArrest => "arrest",
    }
}

/// 劫掠阶段需要选位置的移动模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveMode {
    BanditMove,
    BanditRide,
    NpcMarshalMove,
    MarshalMove,
    PunchKnockback,
}

/// 劫掠阶段等待当前玩家做出决策的挂起状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pending {
    /// 选择移动目标车厢/楼层（或拳击击退方向）。
    Move {
        actor_id: String,
        mode: MoveMode,
        victim_id: Option<String>,
        dests: Vec<DestOption>,
    },
    /// 在椭圆牌桌席位上点选射击/拳击/逮捕目标。
    Target {
        actor_id: String,
        mode: TargetMode,
        targets: Vec<String>,
        max_targets: u32,
    },
    /// 在同位置多种战利品/人质中挑选一件拾取。
    Rob {
        actor_id: String,
        options: Vec<RobOption>,
    },
    /// 《警匪风云》奇思妙想牌：选择要模拟的基础行动或越狱解救。
    Idea {
        actor_id: String,
        choices: Vec<String>,
    },
}

/// 整场《柯尔特快车》对局权威状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    pub room_id: String,
    pub stage: Stage,
    pub mode: GameMode,
    pub seats: Vec<PlayerSeatView>,
    pub players: BTreeMap<String, PlayerState>,
    /// 列车总节数（`0` 为车头，`1..=num_wagons` 为客车厢；警匪扩展时最后一节 `prison_car` 为囚车）。
    pub num_cars: usize,
    /// 若启用警匪风云，指向囚车下标（位于列车最尾部）。
    pub prison_car: Option<usize>,
    /// 各地点（车厢内/顶、驿马车内/顶）当前散落的战利品。
    pub map_loot: BTreeMap<String, Vec<LootItem>>,
    /// 驿马车车厢内待绑架的人质牌。
    pub stagecoach_hostages: Vec<HostageKind>,
    /// 驿马车当前并排的列车车厢下标（初始 0=车头，随移动向车尾递增）。
    pub stagecoach_pos: usize,
    /// 《车马飞渡》霰弹枪守卫位置。
    pub shotgun_loc: Option<Location>,
    /// 基础/车马模式中的 NPC 警长所在车厢（始终在车内）。
    pub npc_marshal_car: Option<usize>,
    /// 警匪风云模式中扮演警长的玩家 ID。
    pub marshal_player_id: Option<String>,
    /// 警长本局抽取的 5 项个人目标。
    pub marshal_goals: Vec<MarshalGoalKind>,
    /// 5 张本局回合牌（下标 0..5）。
    pub round_deck: Vec<RoundCard>,
    /// 当前轮次（1..=5，开局前为 1）。
    pub round_num: u32,
    /// 当前轮次的先手玩家在 `seats` 中的下标。
    pub first_seat_idx: usize,
    /// 谋划阶段当前槽位下标。
    pub slot_idx: usize,
    /// 当前槽位内已轮到的顺位偏移（0..seats.len()）。
    pub turn_in_slot: usize,
    /// 加速双动（SpeedingUp）下当前玩家是否正打出第 2 张。
    pub speed_second: bool,
    /// 当前轮次公共行动牌堆（按出牌先后顺序排列）。
    pub action_stack: Vec<PlayedEntry>,
    /// 劫掠阶段当前已结算到的牌堆下标。
    pub resolve_cursor: usize,
    /// 当前等待交互的挂起决策。
    pub pending: Option<Pending>,
    /// 实体卡牌与战利品递增编号器。
    pub next_id: u32,
    /// 公开最近一条战报摘要（展示于牌桌标题下方）。
    pub summary: String,
    /// 终局胜利结果缓存。
    pub outcome: Option<VictoryResult>,
}

/// 将 `Location` 编码为稳定 `BTreeMap` 键（如 `"c0_in"`, `"sc_roof"`）。
pub fn loc_key(loc: Location) -> String {
    let z = match loc.zone {
        ZoneKind::Car(i) => format!("c{i}"),
        ZoneKind::Stagecoach => "sc".to_string(),
    };
    let f = match loc.floor {
        Floor::Inside => "in",
        Floor::Roof => "rf",
    };
    format!("{z}_{f}")
}

impl Board {
    /// 依据房间玩法初始化列车和玩家，直接进入第一轮谋划。
    pub fn new(
        room_id: String,
        seats: Vec<PlayerSeatView>,
        mode: GameMode,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) -> Self {
        let mut board = Self {
            room_id,
            stage: Stage::Schemin,
            mode,
            seats,
            players: BTreeMap::new(),
            num_cars: 4,
            prison_car: None,
            map_loot: BTreeMap::new(),
            stagecoach_hostages: Vec::new(),
            stagecoach_pos: 0,
            shotgun_loc: None,
            npc_marshal_car: Some(0),
            marshal_player_id: None,
            marshal_goals: Vec::new(),
            round_deck: Vec::new(),
            round_num: 1,
            first_seat_idx: 0,
            slot_idx: 0,
            turn_in_slot: 0,
            speed_second: false,
            action_stack: Vec::new(),
            resolve_cursor: 0,
            pending: None,
            next_id: 0,
            summary: String::new(),
            outcome: None,
        };
        board.setup_mode(rng, events);
        board
    }

    /// 检查给定 `actor_id` 是否在参战席位中。
    pub fn has_seat(&self, actor_id: &str) -> bool {
        self.seats.iter().any(|s| s.actor_id == actor_id)
    }

    /// 席位角色立绘键。缺席时回退到通用匪徒图。
    pub fn portrait_asset_of(&self, actor_id: &str) -> String {
        self.players
            .get(actor_id)
            .map(|player| player.character.portrait_asset().to_string())
            .unwrap_or_else(|| "char_ghost".into())
    }

    /// 查找席位显示名。
    pub fn seat_name<'a>(&'a self, actor_id: &'a str) -> &'a str {
        self.seats
            .iter()
            .find(|s| s.actor_id == actor_id)
            .map(|s| s.display_name.as_str())
            .unwrap_or(actor_id)
    }

    /// 获取当前轮次的回合牌。
    pub fn current_round_card(&self) -> Option<&RoundCard> {
        let idx = self.round_num.saturating_sub(1) as usize;
        self.round_deck.get(idx)
    }

    /// 获取谋划阶段当前槽位规则。
    pub fn current_slot(&self) -> Option<TurnSlot> {
        self.current_round_card()
            .and_then(|rc| rc.slots.get(self.slot_idx).copied())
    }

    /// 获取某节车厢中文名称。
    pub fn car_label(&self, zone: ZoneKind) -> String {
        match zone {
            ZoneKind::Car(0) => "车头".into(),
            ZoneKind::Car(i) if self.prison_car == Some(i) => "囚车".into(),
            ZoneKind::Car(i) => format!("{i}号车厢"),
            ZoneKind::Stagecoach => "驿马车".into(),
        }
    }

    /// 获取某地点的完整中文坐标名称（如 `"车头内"`、`"2号车厢顶"`、`"驿马车内"`）。
    pub fn loc_label(&self, loc: Location) -> String {
        format!("{}{}", self.car_label(loc.zone), loc.floor.label())
    }

    /// 返回某节区域的卡牌素材键。
    pub fn car_asset(&self, zone: ZoneKind) -> &'static str {
        match zone {
            ZoneKind::Car(0) => "car_locomotive",
            ZoneKind::Car(i) if self.prison_car == Some(i) => "car_prison",
            ZoneKind::Car(_) => "car_wagon",
            ZoneKind::Stagecoach => "car_stagecoach",
        }
    }

    /// 返回当前应该行动的玩家 ID。
    pub fn active_actor(&self) -> Option<String> {
        match self.stage {
            Stage::Over => None,
            Stage::Schemin => {
                let n = self.seats.len();
                if n == 0 {
                    return None;
                }
                let reverse = self.current_slot() == Some(TurnSlot::Reverse);
                let idx = if reverse {
                    // 折返格：从先手前一位起逆时针回到先手
                    (self.first_seat_idx + n - 1 - (self.turn_in_slot % n)) % n
                } else {
                    (self.first_seat_idx + (self.turn_in_slot % n)) % n
                };
                self.seats.get(idx).map(|s| s.actor_id.clone())
            }
            Stage::Stealin => match &self.pending {
                Some(Pending::Move { actor_id, .. })
                | Some(Pending::Target { actor_id, .. })
                | Some(Pending::Rob { actor_id, .. })
                | Some(Pending::Idea { actor_id, .. }) => Some(actor_id.clone()),
                None => None,
            },
        }
    }

    /// 构造宿主阶段元信息。
    pub fn phase(&self) -> Phase {
        let active = self.active_actor();
        Phase {
            name: self.stage.id().into(),
            round_num: self.round_num,
            floor_mode: FloorMode::Sequential,
            active_speaker_id: active,
        }
    }

    /// 根据所选模式完成开局布阵、角色分配、战利品摆放与第 1 轮发牌。
    fn setup_mode(&mut self, rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        let mode = self.mode;
        let n = self.seats.len();

        // 1. 列车节数：2-3 人 4 节，4-5 人 5 节，6-7 人 6 节；警匪扩展在尾部追加 1 节囚车
        let base_cars = if n <= 3 {
            4
        } else if n <= 5 {
            5
        } else {
            6
        };
        if mode.has_marshal_exp() {
            self.num_cars = base_cars + 1;
            self.prison_car = Some(base_cars);
        } else {
            self.num_cars = base_cars;
            self.prison_car = None;
        }
        let last_passenger = base_cars - 1;

        // 2. 分配角色（警匪风云由随机 1 席扮演警长，其余席位扮演匪徒）
        let mut bandit_pool: Vec<Character> = if n >= 7 || mode.has_marshal_exp() || mode.has_stagecoach() {
            Character::ALL_BANDITS.to_vec()
        } else {
            Character::BASE_BANDITS.to_vec()
        };
        shuffle(&mut bandit_pool, rng);

        let marshal_seat = if mode.has_marshal_exp() {
            Some((rng.next_u64() as usize) % n)
        } else {
            None
        };
        self.first_seat_idx = (rng.next_u64() as usize) % n;

        self.players.clear();
        let mut active_bandit_chars = Vec::new();
        for (idx, seat) in self.seats.iter().enumerate() {
            let is_marshal = marshal_seat == Some(idx);
            let ch = if is_marshal {
                self.marshal_player_id = Some(seat.actor_id.clone());
                Character::Marshal
            } else {
                let b = bandit_pool.remove(0);
                active_bandit_chars.push(b);
                b
            };
            let start_loc = if is_marshal {
                Location {
                    zone: ZoneKind::Car(0),
                    floor: Floor::Inside,
                }
            } else {
                let car = if idx % 2 == 0 {
                    last_passenger
                } else {
                    last_passenger.saturating_sub(1).max(1)
                };
                Location {
                    zone: ZoneKind::Car(car),
                    floor: Floor::Inside,
                }
            };
            let mut deck = if is_marshal {
                build_marshal_deck(mode, &mut self.next_id)
            } else {
                build_bandit_deck(mode, &mut self.next_id)
            };
            shuffle(&mut deck, rng);

            // 每名匪徒开局自带 1 个 $250 钱袋（警长不带钱袋）
            let mut start_loot = Vec::new();
            if !is_marshal {
                self.next_id += 1;
                start_loot.push(LootItem {
                    id: format!("lp{:03}", self.next_id),
                    kind: LootKind::Purse(250),
                });
            }

            self.players.insert(
                seat.actor_id.clone(),
                PlayerState {
                    character: ch,
                    location: start_loc,
                    imprisoned: false,
                    partner_freed: false,
                    hand: Vec::new(),
                    deck,
                    discard: Vec::new(),
                    bullets_left: if is_marshal { 12 } else { 6 },
                    bullets_fired: 0,
                    loot: start_loot,
                    hostages: Vec::new(),
                    whiskey_normal: 0,
                    whiskey_old: 0,
                    wanted_captured: false,
                    captured_wanteds: 0,
                    times_punched: 0,
                    times_shot: 0,
                    wound_no_rob: false,
                    wound_no_punch: false,
                    extra_play_pending: false,
                },
            );
        }

        // 3. 布置列车战利品：车头放 $1000 保险箱（警匪扩展加 2 个邮袋），客车厢按原版配比放钱袋与宝石
        self.map_loot.clear();
        self.add_map_loot(
            Location {
                zone: ZoneKind::Car(0),
                floor: Floor::Inside,
            },
            LootKind::Strongbox,
        );
        if mode.has_marshal_exp() {
            self.add_map_loot(
                Location {
                    zone: ZoneKind::Car(0),
                    floor: Floor::Inside,
                },
                LootKind::MailBag(500),
            );
            self.add_map_loot(
                Location {
                    zone: ZoneKind::Car(0),
                    floor: Floor::Inside,
                },
                LootKind::MailBag(250),
            );
        }

        // 洗匀钱袋面额池（原版：250×8, 300×2, 350×2, 400×2, 450×2, 500×2）
        let mut purse_vals = vec![
            250, 250, 250, 250, 250, 250, 300, 300, 350, 350, 400, 400, 450, 450, 500, 500,
        ];
        shuffle(&mut purse_vals, rng);

        // 客车厢 1..=last_passenger 配比（宝石 + 钱袋 + 车马扩展威士忌）
        let wagon_specs: [(usize, usize); 5] = [
            (1, 3), // 1 宝石 + 3 钱袋
            (3, 0), // 3 宝石
            (1, 1), // 1 宝石 + 1 钱袋
            (0, 3), // 3 钱袋
            (1, 2), // 1 宝石 + 2 钱袋
        ];
        for car in 1..=last_passenger {
            let (jewels, purses) = wagon_specs[(car - 1) % wagon_specs.len()];
            let loc = Location {
                zone: ZoneKind::Car(car),
                floor: Floor::Inside,
            };
            for _ in 0..jewels {
                self.add_map_loot(loc, LootKind::Jewel);
            }
            for _ in 0..purses {
                let val = purse_vals.pop().unwrap_or(300);
                self.add_map_loot(loc, LootKind::Purse(val));
            }
            if mode.has_stagecoach() {
                let flask = if car % 2 == 1 {
                    LootKind::WhiskeyNormal
                } else {
                    LootKind::WhiskeyOld
                };
                self.add_map_loot(loc, flask);
            }
        }

        // 4. NPC 警长或玩家警长 + 个人目标
        if mode.has_marshal_exp() {
            self.npc_marshal_car = None;
            let mut goal_pool = vec![
                MarshalGoalKind::ProtectStrongbox,
                MarshalGoalKind::ProtectMailBag,
                MarshalGoalKind::FireFourShots,
                MarshalGoalKind::ArrestTwoBandits,
                MarshalGoalKind::NeverPunched,
                MarshalGoalKind::AtMostOneShot,
            ];
            for ch in active_bandit_chars.iter().take(2) {
                goal_pool.push(MarshalGoalKind::CaptureBandit(*ch));
            }
            shuffle(&mut goal_pool, rng);
            self.marshal_goals = goal_pool.into_iter().take(5).collect();
        } else {
            self.npc_marshal_car = Some(0);
            self.marshal_goals.clear();
        }

        // 5. 《车马飞渡》：驿马车 + 保险箱 + 4 张随机人质 + 霰弹枪守卫
        if mode.has_stagecoach() {
            self.stagecoach_pos = 0;
            self.shotgun_loc = Some(Location {
                zone: ZoneKind::Stagecoach,
                floor: Floor::Roof,
            });
            self.add_map_loot(
                Location {
                    zone: ZoneKind::Stagecoach,
                    floor: Floor::Inside,
                },
                LootKind::Strongbox,
            );
            let mut hpool = HostageKind::ALL.to_vec();
            shuffle(&mut hpool, rng);
            self.stagecoach_hostages = hpool.into_iter().take(4).collect();
        } else {
            self.shotgun_loc = None;
            self.stagecoach_hostages.clear();
        }

        // 6. 构建 5 轮回合牌并开启第 1 轮谋划阶段
        self.round_deck = build_round_deck(mode, n, rng);
        self.round_num = 1;
        events.push(NewEvent {
            event_type: "mode_selected".into(),
            actor_id: None,
            payload: json!({
                "mode": mode.code(),
                "mode_label": mode.label(),
                "num_cars": self.num_cars,
                "stagecoach": mode.has_stagecoach(),
                "marshal_exp": mode.has_marshal_exp(),
            }),
            visibility: VisibilityScope::Public,
        });

        self.start_round(rng, events);
    }

    /// 在指定地图坐标放置一件战利品。
    pub fn add_map_loot(&mut self, loc: Location, kind: LootKind) {
        self.next_id += 1;
        let id = format!("lp{:03}", self.next_id);
        self.map_loot
            .entry(loc_key(loc))
            .or_default()
            .push(LootItem { id, kind });
    }

    /// 开启当前 `round_num` 轮次的谋划阶段（重洗发牌并重置槽位）。
    pub fn start_round(&mut self, rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        self.stage = Stage::Schemin;
        self.slot_idx = 0;
        self.turn_in_slot = 0;
        self.speed_second = false;
        self.action_stack.clear();
        self.resolve_cursor = 0;
        self.pending = None;

        let seat_ids: Vec<String> = self.seats.iter().map(|s| s.actor_id.clone()).collect();
        for actor_id in seat_ids {
            let mut drawn_ids = Vec::new();
            if let Some(ps) = self.players.get_mut(&actor_id) {
                ps.wound_no_rob = false;
                ps.wound_no_punch = false;
                ps.extra_play_pending = false;
                // 上轮剩余手牌与弃牌堆全部洗回牌库
                ps.deck.append(&mut ps.hand);
                ps.deck.append(&mut ps.discard);
                shuffle(&mut ps.deck, rng);

                let mut draw_n: usize = if ps.character == Character::Doc { 7 } else { 6 };
                if ps.hostages.contains(&HostageKind::Priest) {
                    draw_n = draw_n.saturating_sub(1).max(4);
                }
                for _ in 0..draw_n {
                    if let Some(card) = ps.deck.pop() {
                        drawn_ids.push(card.id.clone());
                        ps.hand.push(card);
                    }
                }
            }
            if !drawn_ids.is_empty() {
                events.push(NewEvent {
                    event_type: "hand_dealt".into(),
                    actor_id: Some(actor_id.clone()),
                    payload: json!({ "card_ids": drawn_ids }),
                    visibility: VisibilityScope::Players {
                        targets: vec![actor_id],
                    },
                });
            }
        }

        let rc_name = self
            .current_round_card()
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "常规路段".into());
        let first_name = self
            .active_actor()
            .map(|id| self.seat_name(&id).to_string())
            .unwrap_or_default();
        self.summary = format!(
            "第 {}/5 轮「{}」开始！谋划阶段由 {} 先手出牌。",
            self.round_num, rc_name, first_name
        );
        events.push(NewEvent {
            event_type: "round_started".into(),
            actor_id: None,
            payload: json!({
                "round_num": self.round_num,
                "round_name": rc_name,
            }),
            visibility: VisibilityScope::Public,
        });
    }

    /// 为指定玩家补摸 `count` 张牌（牌库不足时将弃牌堆洗入）。
    pub fn draw_cards_for(
        &mut self,
        actor_id: &str,
        count: usize,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) -> usize {
        let mut drawn_ids = Vec::new();
        if let Some(ps) = self.players.get_mut(actor_id) {
            for _ in 0..count {
                if ps.deck.is_empty() && !ps.discard.is_empty() {
                    ps.deck.append(&mut ps.discard);
                    shuffle(&mut ps.deck, rng);
                }
                if let Some(card) = ps.deck.pop() {
                    drawn_ids.push(card.id.clone());
                    ps.hand.push(card);
                }
            }
        }
        let n = drawn_ids.len();
        if n > 0 {
            events.push(NewEvent {
                event_type: "cards_drawn".into(),
                actor_id: Some(actor_id.into()),
                payload: json!({ "card_ids": drawn_ids }),
                visibility: VisibilityScope::Players {
                    targets: vec![actor_id.into()],
                },
            });
        }
        n
    }

    /// 向受害者弃牌堆塞入 1 张中弹卡（同步推送私密发牌事件保证零泄密审计通过）。
    pub fn give_bullet(
        &mut self,
        victim_id: &str,
        shooter: Option<Character>,
        wound: BulletWound,
        events: &mut Vec<NewEvent>,
    ) {
        self.next_id += 1;
        let card_id = format!("bu{:03}", self.next_id);
        let mut dropped_loot_msg: Option<String> = None;
        if let Some(ps) = self.players.get_mut(victim_id) {
            ps.times_shot += 1;
            ps.discard.push(Card {
                id: card_id.clone(),
                kind: ActionKind::Bullet { shooter, wound },
            });
            match wound {
                BulletWound::NoRob => ps.wound_no_rob = true,
                BulletWound::NoPunch => ps.wound_no_punch = true,
                BulletWound::DropLoot => {
                    ps.location.floor = Floor::Inside;
                    if let Some(pos) = ps
                        .loot
                        .iter()
                        .position(|i| matches!(i.kind, LootKind::Purse(_)))
                    {
                        let item = ps.loot.remove(pos);
                        let drop_loc = ps.location;
                        dropped_loot_msg = Some(item.kind.public_label().into());
                        self.map_loot.entry(loc_key(drop_loc)).or_default().push(item);
                    }
                }
                BulletWound::Normal => {}
            }
        }
        events.push(NewEvent {
            event_type: "bullet_received".into(),
            actor_id: Some(victim_id.into()),
            payload: json!({ "card_id": card_id }),
            visibility: VisibilityScope::Players {
                targets: vec![victim_id.into()],
            },
        });
        if let Some(loot_lbl) = dropped_loot_msg {
            events.push(NewEvent {
                event_type: "bullet_drop".into(),
                actor_id: Some(victim_id.into()),
                payload: json!({ "loot": loot_lbl }),
                visibility: VisibilityScope::Public,
            });
        }
    }

    /// 谋划阶段推进到下一位玩家或下一槽位；全槽位出完后进入劫掠阶段。
    pub fn advance_schemin(&mut self, rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        // 检查陈年威士忌赋予的额外连出机会
        if let Some(actor_id) = self.active_actor()
            && let Some(ps) = self.players.get_mut(&actor_id)
            && ps.extra_play_pending
        {
            ps.extra_play_pending = false;
            self.summary = format!(
                "{} 借着陈年威士忌的酒劲再出一张牌！",
                self.seat_name(&actor_id)
            );
            return;
        }

        // 检查加速双动（SpeedingUp）是否刚出完第 1 张
        if self.current_slot() == Some(TurnSlot::SpeedingUp) && !self.speed_second {
            self.speed_second = true;
            if let Some(actor_id) = self.active_actor() {
                self.summary = format!(
                    "加速连动！{} 请打出本槽位第 2 张牌。",
                    self.seat_name(&actor_id)
                );
            }
            return;
        }
        self.speed_second = false;

        self.turn_in_slot += 1;
        if self.turn_in_slot >= self.seats.len() {
            self.turn_in_slot = 0;
            self.slot_idx += 1;
        }

        let total_slots = self
            .current_round_card()
            .map(|r| r.slots.len())
            .unwrap_or(0);
        if self.slot_idx >= total_slots {
            // 进入劫掠阶段！
            self.stage = Stage::Stealin;
            self.resolve_cursor = 0;
            self.pending = None;
            events.push(NewEvent {
                event_type: "stealin_started".into(),
                actor_id: None,
                payload: json!({
                    "round_num": self.round_num,
                    "stack_size": self.action_stack.len(),
                }),
                visibility: VisibilityScope::Public,
            });
            self.step_stealin(rng, events);
        } else if let Some(next_id) = self.active_actor() {
            let slot_lbl = self
                .current_slot()
                .map(|s| s.label())
                .unwrap_or("明牌");
            self.summary = format!(
                "第 {}/5 轮谋划（{}）：轮到 {} 出牌或摸 3 张。",
                self.round_num,
                slot_lbl,
                self.seat_name(&next_id)
            );
        }
    }

    /// 推进劫掠阶段：没有合法落点的行动就地落空并继续，凡是还能选的行动都停下来等出牌者。
    pub fn step_stealin(&mut self, rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        while self.stage == Stage::Stealin && self.pending.is_none() {
            if self.resolve_cursor >= self.action_stack.len() {
                self.finish_round(rng, events);
                return;
            }
            let idx = self.resolve_cursor;
            self.resolve_cursor += 1;
            self.action_stack[idx].revealed = true;
            let entry = self.action_stack[idx].clone();

            // 将结算过的行动牌放入玩家弃牌堆
            if let Some(ps) = self.players.get_mut(&entry.actor_id) {
                ps.discard.push(Card {
                    id: entry.card_id.clone(),
                    kind: entry.kind,
                });
            }

            let ch = self.players[&entry.actor_id].character;
            let card_asset = entry.kind.asset_id(ch);
            let title = format!("{} · {}", self.seat_name(&entry.actor_id), entry.kind.label());
            events.push(NewEvent {
                event_type: "card_revealed".into(),
                actor_id: Some(entry.actor_id.clone()),
                payload: json!({
                    "action_code": entry.kind.code(),
                    "action_label": entry.kind.label(),
                    "asset_id": card_asset,
                    "card_asset": card_asset,
                    "token_asset": ch.portrait_asset(),
                    "title": title,
                    "detail": entry.kind.label(),
                }),
                visibility: VisibilityScope::Public,
            });

            self.resolve_action_kind(&entry.actor_id, entry.kind, rng, events);
        }
    }

    /// 结算一张行动牌的具体效果（可被奇思妙想牌二次调用）。
    ///
    /// 位移、击退与战利品都写进公开事件，供演出投影还原锚点。
    pub fn resolve_action_kind(
        &mut self,
        actor_id: &str,
        kind: ActionKind,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        self.resolve_action_effects(actor_id, kind, rng, events);
    }

    /// 结算行动效果本身。
    fn resolve_action_effects(
        &mut self,
        actor_id: &str,
        kind: ActionKind,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        let ps = match self.players.get(actor_id) {
            Some(p) => p.clone(),
            None => return,
        };
        let actor_name = self.seat_name(actor_id).to_string();

        // 若匪徒正被关押在囚车内：上下层或奇思妙想可越狱至囚车车顶；其他行动受铁窗限制！
        if ps.imprisoned {
            match kind {
                ActionKind::Floor | ActionKind::Ride | ActionKind::BrilliantIdea => {
                    if let Some(p) = self.players.get_mut(actor_id) {
                        p.imprisoned = false;
                        p.location.floor = Floor::Roof;
                    }
                    self.summary = format!("{actor_name} 撬开囚车天窗成功越狱至囚车车顶！");
                    let roof = Location {
                        zone: ps.location.zone,
                        floor: Floor::Roof,
                    };
                    events.push(NewEvent {
                        event_type: "prison_escaped".into(),
                        actor_id: Some(actor_id.into()),
                        payload: json!({
                            "summary": self.summary,
                            "from_level": loc_key(ps.location),
                            "to_level": loc_key(roof),
                            "mover_id": actor_id,
                            "token_asset": ps.character.portrait_asset(),
                            "title": format!("{actor_name} 越狱"),
                            "detail": self.summary,
                        }),
                        visibility: VisibilityScope::Public,
                    });
                    return;
                }
                _ => {
                    self.summary = format!("{actor_name} 身陷囚车无法执行「{}」，行动落空。", kind.label());
                    return;
                }
            }
        }

        match kind {
            ActionKind::Move => {
                let dests = self.valid_bandit_moves(&ps, false);
                self.dispatch_move(actor_id, MoveMode::BanditMove, None, dests, rng, events);
            }
            ActionKind::Floor => {
                let dests = self.valid_floor_moves(&ps);
                self.dispatch_move(actor_id, MoveMode::BanditMove, None, dests, rng, events);
            }
            ActionKind::Ride => {
                // 骑乘时驿马车同步向车尾推进 1 节（若尚未停在车尾）
                if self.mode.has_stagecoach() && self.stagecoach_pos + 1 < self.num_cars {
                    self.stagecoach_pos += 1;
                }
                let dests = self.valid_ride_moves(&ps);
                self.dispatch_move(actor_id, MoveMode::BanditRide, None, dests, rng, events);
            }
            ActionKind::MoveMarshal => {
                let dests = self.valid_npc_marshal_moves();
                self.dispatch_move(actor_id, MoveMode::NpcMarshalMove, None, dests, rng, events);
            }
            ActionKind::MarshalMove => {
                let dests = self.valid_marshal_moves(&ps, 1, false);
                self.dispatch_move(actor_id, MoveMode::MarshalMove, None, dests, rng, events);
            }
            ActionKind::MarshalSprint => {
                let dests = self.valid_marshal_moves(&ps, 2, false);
                self.dispatch_move(actor_id, MoveMode::MarshalMove, None, dests, rng, events);
            }
            ActionKind::MarshalRide => {
                if self.mode.has_stagecoach() && self.stagecoach_pos + 1 < self.num_cars {
                    self.stagecoach_pos += 1;
                }
                let dests = self.valid_marshal_moves(&ps, 3, true);
                self.dispatch_move(actor_id, MoveMode::MarshalMove, None, dests, rng, events);
            }
            ActionKind::MarshalFloor => {
                let mut next = ps.location;
                next.floor = next.floor.flip();
                let dests = self.make_dest_options(core::iter::once(next).collect::<BTreeSet<_>>());
                self.dispatch_move(actor_id, MoveMode::MarshalMove, None, dests, rng, events);
            }
            ActionKind::Shoot => {
                if ps.bullets_left == 0 {
                    self.summary = format!("{actor_name} 扣动扳机却已弹尽粮绝！");
                    return;
                }
                let targets = self.valid_shoot_targets(actor_id, &ps);
                self.dispatch_target(actor_id, TargetMode::Shoot, targets, 1, rng, events);
            }
            ActionKind::MarshalShoot => {
                if ps.bullets_left == 0 {
                    self.summary = format!("{actor_name} 双枪弹匣已空！");
                    return;
                }
                let targets = self.valid_shoot_targets(actor_id, &ps);
                let max_t = if ps.bullets_left >= 2 { 2 } else { 1 };
                self.dispatch_target(actor_id, TargetMode::MarshalShoot, targets, max_t, rng, events);
            }
            ActionKind::Punch => {
                if ps.wound_no_punch {
                    self.summary = format!("{actor_name} 受警长封拳弹所伤，本轮无法出拳！");
                    return;
                }
                // 若与霰弹枪守卫同处，且没有其他匪徒或直接击退守卫
                if self.shotgun_loc == Some(ps.location) {
                    let targets = self.valid_punch_targets(actor_id, &ps);
                    if targets.is_empty() {
                        // 直接将霰弹枪守卫一拳击退到并排火车车顶！
                        let dest = Location {
                            zone: ZoneKind::Car(self.stagecoach_pos),
                            floor: Floor::Roof,
                        };
                        let from_level = loc_key(ps.location);
                        self.shotgun_loc = Some(dest);
                        self.summary = format!(
                            "{actor_name} 一记重拳将霰弹枪守卫打飞至 {}！",
                            self.loc_label(dest)
                        );
                        events.push(NewEvent {
                            event_type: "shotgun_punched".into(),
                            actor_id: Some(actor_id.into()),
                            payload: json!({
                                "dest": self.loc_label(dest),
                                "from_level": from_level,
                                "to_level": loc_key(dest),
                                "mover_id": "shotgun",
                                "token_asset": "card_rider_shotgun",
                                "card_asset": "card_rider_shotgun",
                                "title": format!("{actor_name} 击飞守卫"),
                                "detail": self.summary,
                            }),
                            visibility: VisibilityScope::Public,
                        });
                        return;
                    }
                }
                let targets = self.valid_punch_targets(actor_id, &ps);
                self.dispatch_target(actor_id, TargetMode::Punch, targets, 1, rng, events);
            }
            ActionKind::MarshalArrest => {
                let targets = self.valid_arrest_targets(actor_id, &ps);
                self.dispatch_target(actor_id, TargetMode::MarshalArrest, targets, 1, rng, events);
            }
            ActionKind::Rob => {
                if ps.wound_no_rob {
                    self.summary = format!("{actor_name} 受警长封掠弹所伤，本轮无法劫掠！");
                    return;
                }
                // 在囚车内或车顶可顺带解救自己的帮手同伴（+$500 赏金）
                if self.prison_car.is_some()
                    && ps.location.zone == ZoneKind::Car(self.prison_car.unwrap())
                    && !ps.partner_freed
                {
                    if let Some(p) = self.players.get_mut(actor_id) {
                        p.partner_freed = true;
                    }
                    self.summary = format!("{actor_name} 砸开囚车铁锁救出同伴，额外赢得 $500 义气赏金！");
                    events.push(NewEvent {
                        event_type: "partner_freed".into(),
                        actor_id: Some(actor_id.into()),
                        payload: json!({ "bonus": 500 }),
                        visibility: VisibilityScope::Public,
                    });
                    return;
                }
                let opts = self.valid_rob_options(&ps);
                if opts.is_empty() {
                    self.summary = format!("{actor_name} 在 {} 翻找一圈，空手而归。", self.loc_label(ps.location));
                } else if opts.len() == 1 {
                    let chosen = opts[0].clone();
                    self.apply_rob_option(actor_id, &chosen, events);
                } else {
                    self.summary = format!(
                        "{actor_name} 在 {} 发现多件财宝，请选择劫掠目标。",
                        self.loc_label(ps.location)
                    );
                    self.pending = Some(Pending::Rob {
                        actor_id: actor_id.into(),
                        options: opts,
                    });
                }
            }
            ActionKind::BrilliantIdea => {
                let choices = vec![
                    "move".into(),
                    "floor".into(),
                    "shoot".into(),
                    "punch".into(),
                    "rob".into(),
                ];
                self.summary = format!("{actor_name} 发动「奇思妙想」，请选择一项行动执行！");
                self.pending = Some(Pending::Idea {
                    actor_id: actor_id.into(),
                    choices,
                });
            }
            ActionKind::Bullet { .. } => {}
        }
    }

    /// 派发移动决策：没有落点或只有一个落点时直接演出；两个及以上才停下来询问。
    fn dispatch_move(
        &mut self,
        actor_id: &str,
        mode: MoveMode,
        victim_id: Option<String>,
        dests: Vec<DestOption>,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        if dests.is_empty() {
            self.summary = format!("{} 当前没有可移动的目的地。", self.seat_name(actor_id));
            return;
        }
        if dests.len() == 1 {
            let loc = dests[0].location;
            self.apply_move_to(actor_id, mode, victim_id, loc, rng, events);
            return;
        }
        self.summary = match mode {
            MoveMode::NpcMarshalMove => {
                format!("{} 请选择 NPC 警长移往的车厢。", self.seat_name(actor_id))
            }
            MoveMode::PunchKnockback => {
                format!("{} 请选择将对手击退的方向。", self.seat_name(actor_id))
            }
            _ => format!("{} 请选择移动目的地。", self.seat_name(actor_id)),
        };
        self.pending = Some(Pending::Move {
            actor_id: actor_id.into(),
            mode,
            victim_id,
            dests,
        });
    }

    /// 派发目标决策：没有目标则落空，只有一个目标直接演出，多个目标才询问。
    fn dispatch_target(
        &mut self,
        actor_id: &str,
        mode: TargetMode,
        targets: Vec<String>,
        max_targets: u32,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        if targets.is_empty() {
            let verb = match mode {
                TargetMode::Shoot | TargetMode::MarshalShoot => "射击",
                TargetMode::Punch => "拳击",
                TargetMode::MarshalArrest => "逮捕",
            };
            self.summary = format!("{} 尝试{verb}，但射程内没有合法目标！", self.seat_name(actor_id));
            return;
        }
        if targets.len() == 1 {
            self.apply_targets(actor_id, mode, &targets, rng, events);
            return;
        }
        let verb = match mode {
            TargetMode::Shoot => "射击目标",
            TargetMode::MarshalShoot => "双枪射击目标（可选 1–2 名）",
            TargetMode::Punch => "拳击目标",
            TargetMode::MarshalArrest => "逮捕目标",
        };
        self.summary = format!("{} 请点选{verb}。", self.seat_name(actor_id));
        self.pending = Some(Pending::Target {
            actor_id: actor_id.into(),
            mode,
            targets,
            max_targets,
        });
    }

    /// 当前劫掠决策的指纹。同一阶段里换了一道题时，用来刷新行动计时。
    pub fn decision_token(&self) -> Option<String> {
        let kind = match &self.pending {
            None => return None,
            Some(Pending::Move {
                actor_id,
                mode,
                dests,
                ..
            }) => format!(
                "move:{actor_id}:{}:{}",
                move_mode_tag(*mode),
                dests.first().map(|d| d.code.as_str()).unwrap_or("")
            ),
            Some(Pending::Target {
                actor_id,
                mode,
                targets,
                ..
            }) => format!(
                "target:{actor_id}:{}:{}",
                target_mode_tag(*mode),
                targets.first().map(String::as_str).unwrap_or("")
            ),
            Some(Pending::Rob { actor_id, options }) => format!(
                "rob:{actor_id}:{}",
                options.first().map(|o| o.code.as_str()).unwrap_or("")
            ),
            Some(Pending::Idea { actor_id, .. }) => format!("idea:{actor_id}"),
        };
        Some(format!("{}:{kind}", self.resolve_cursor))
    }

    /// 执行移动结算并处理 NPC 警长遭遇与霰弹枪守卫判定。
    pub fn apply_move_to(
        &mut self,
        actor_id: &str,
        mode: MoveMode,
        victim_id: Option<String>,
        dest: Location,
        _rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        let mover = match mode {
            MoveMode::PunchKnockback => victim_id.clone(),
            _ => Some(actor_id.to_string()),
        };
        let origin = mover
            .as_ref()
            .and_then(|id| self.players.get(id).map(|p| p.location));
        let from_marshal = self.npc_marshal_car;
        match mode {
            MoveMode::NpcMarshalMove => {
                if let ZoneKind::Car(car) = dest.zone {
                    self.npc_marshal_car = Some(car);
                    let inside = Location {
                        zone: ZoneKind::Car(car),
                        floor: Floor::Inside,
                    };
                    let roof = Location {
                        zone: ZoneKind::Car(car),
                        floor: Floor::Roof,
                    };
                    let mut chased = Vec::new();
                    let mut chased_moves = Vec::new();
                    let seat_ids: Vec<String> = self.seats.iter().map(|s| s.actor_id.clone()).collect();
                    for sid in &seat_ids {
                        if self.players[sid].location == inside {
                            self.players.get_mut(sid).unwrap().location.floor = Floor::Roof;
                            self.give_bullet(sid, None, BulletWound::Normal, events);
                            chased.push(self.seat_name(sid).to_string());
                            chased_moves.push(json!({
                                "mover_id": sid,
                                "from_level": loc_key(inside),
                                "to_level": loc_key(roof),
                                "token_asset": self.portrait_asset_of(sid),
                            }));
                        }
                    }
                    self.summary = if chased.is_empty() {
                        format!("{} 调动警长前往 {}。", self.seat_name(actor_id), self.car_label(dest.zone))
                    } else {
                        format!(
                            "{} 调动警长冲进 {}，{} 中弹并被迫爬上车顶！",
                            self.seat_name(actor_id),
                            self.car_label(dest.zone),
                            chased.join("、")
                        )
                    };
                    events.push(NewEvent {
                        event_type: "marshal_moved".into(),
                        actor_id: Some(actor_id.into()),
                        payload: json!({
                            "car": car,
                            "chased": chased,
                            "chased_moves": chased_moves,
                            "from_level": from_marshal.map(|index| loc_key(Location {
                                zone: ZoneKind::Car(index),
                                floor: Floor::Inside,
                            })),
                            "to_level": loc_key(inside),
                            "mover_id": "npc_marshal",
                            "token_asset": "token_sheriff",
                            "title": "警长移动",
                            "detail": self.summary,
                        }),
                        visibility: VisibilityScope::Public,
                    });
                }
            }
            MoveMode::PunchKnockback => {
                if let Some(vid) = victim_id {
                    if let Some(vp) = self.players.get_mut(&vid) {
                        vp.location = dest;
                    }
                    self.summary = format!(
                        "{} 将 {} 击退至 {}！",
                        self.seat_name(actor_id),
                        self.seat_name(&vid),
                        self.loc_label(dest)
                    );
                    self.check_npc_marshal_encounter(&vid, events);
                    let arrived = self.players.get(&vid).map(|p| p.location).unwrap_or(dest);
                    events.push(NewEvent {
                        event_type: "player_knocked".into(),
                        actor_id: Some(actor_id.into()),
                        payload: json!({
                            "from_level": origin.map(loc_key),
                            "to_level": loc_key(arrived),
                            "mover_id": vid,
                            "token_asset": self.portrait_asset_of(&vid),
                            "title": format!("{} 被击退", self.seat_name(&vid)),
                            "detail": self.summary,
                        }),
                        visibility: VisibilityScope::Public,
                    });
                }
            }
            MoveMode::BanditMove | MoveMode::BanditRide | MoveMode::MarshalMove => {
                if let Some(ps) = self.players.get_mut(actor_id) {
                    ps.location = dest;
                }
                self.summary = format!(
                    "{} 移动至 {}。",
                    self.seat_name(actor_id),
                    self.loc_label(dest)
                );
                if mode != MoveMode::MarshalMove {
                    self.check_npc_marshal_encounter(actor_id, events);
                }
                let arrived = self.players.get(actor_id).map(|p| p.location).unwrap_or(dest);
                events.push(NewEvent {
                    event_type: "player_moved".into(),
                    actor_id: Some(actor_id.into()),
                    payload: json!({
                        "dest": self.loc_label(arrived),
                        "from_level": origin.map(loc_key),
                        "to_level": loc_key(arrived),
                        "mover_id": actor_id,
                        "token_asset": self.portrait_asset_of(actor_id),
                        "title": format!("{} 移动", self.seat_name(actor_id)),
                        "detail": self.summary,
                    }),
                    visibility: VisibilityScope::Public,
                });
            }
        }
    }

    /// 检查匪徒是否撞见 NPC 警长（车厢内撞见立刻吃中立子弹并被赶上车顶）。
    fn check_npc_marshal_encounter(&mut self, actor_id: &str, events: &mut Vec<NewEvent>) {
        if let Some(mcar) = self.npc_marshal_car {
            let hit = self
                .players
                .get(actor_id)
                .map(|p| {
                    !p.character.is_marshal()
                        && p.location
                            == Location {
                                zone: ZoneKind::Car(mcar),
                                floor: Floor::Inside,
                            }
                })
                .unwrap_or(false);
            if hit {
                self.players.get_mut(actor_id).unwrap().location.floor = Floor::Roof;
                self.give_bullet(actor_id, None, BulletWound::Normal, events);
                self.summary = format!(
                    "{} 撞见车内 NPC 警长！吃下 1 发中立子弹并被迫逃上车顶。",
                    self.seat_name(actor_id)
                );
            }
        }
    }

    /// 执行射击 / 拳击 / 逮捕目标结算。
    pub fn apply_targets(
        &mut self,
        actor_id: &str,
        mode: TargetMode,
        targets: &[String],
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        let shooter_ch = self.players[actor_id].character;
        let actor_name = self.seat_name(actor_id).to_string();

        match mode {
            TargetMode::Shoot | TargetMode::MarshalShoot => {
                let mut hit_names = Vec::new();
                let mut knockbacks = Vec::new();
                for (i, vid) in targets.iter().enumerate() {
                    let can_fire = self.players[actor_id].bullets_left > 0;
                    if !can_fire {
                        break;
                    }
                    if let Some(sp) = self.players.get_mut(actor_id) {
                        sp.bullets_left -= 1;
                        sp.bullets_fired += 1;
                    }
                    let wound = if shooter_ch == Character::Marshal {
                        match (self.players[actor_id].bullets_fired + i as u32) % 4 {
                            0 => BulletWound::NoRob,
                            1 => BulletWound::NoPunch,
                            2 => BulletWound::DropLoot,
                            _ => BulletWound::Normal,
                        }
                    } else {
                        BulletWound::Normal
                    };
                    self.give_bullet(vid, Some(shooter_ch), wound, events);
                    hit_names.push(self.seat_name(vid).to_string());

                    // 姜戈技能：射击命中将目标沿射击方向击退 1 节车厢
                    if shooter_ch == Character::Django {
                        let s_loc = self.players[actor_id].location;
                        let v_loc = self.players[vid].location;
                        if let (ZoneKind::Car(sc), ZoneKind::Car(vc)) = (s_loc.zone, v_loc.zone) {
                            let new_car = if vc > sc && vc + 1 < self.num_cars {
                                Some(vc + 1)
                            } else if vc < sc && vc > 0 {
                                Some(vc - 1)
                            } else {
                                None
                            };
                            if let Some(nc) = new_car {
                                self.players.get_mut(vid).unwrap().location.zone = ZoneKind::Car(nc);
                                self.check_npc_marshal_encounter(vid, events);
                                let arrived = self.players[vid].location;
                                if arrived != v_loc {
                                    knockbacks.push(json!({
                                        "mover_id": vid,
                                        "from_level": loc_key(v_loc),
                                        "to_level": loc_key(arrived),
                                        "token_asset": self.portrait_asset_of(vid),
                                    }));
                                }
                            }
                        }
                    }
                }
                self.summary = format!("{actor_name} 开枪命中 {}！", hit_names.join("、"));
                events.push(NewEvent {
                    event_type: "shot_fired".into(),
                    actor_id: Some(actor_id.into()),
                    payload: json!({
                        "targets": hit_names,
                        "knockbacks": knockbacks,
                        "token_asset": shooter_ch.portrait_asset(),
                        "title": format!("{actor_name} 射击"),
                        "detail": self.summary,
                    }),
                    visibility: VisibilityScope::Public,
                });
            }
            TargetMode::Punch => {
                if let Some(vid) = targets.first() {
                    let v_name = self.seat_name(vid).to_string();
                    let v_loc = self.players[vid].location;
                    if let Some(vp) = self.players.get_mut(vid) {
                        vp.times_punched += 1;
                    }
                    // 击落一件战利品（优先选钱袋以触发夏安偷袋技能，否则宝石/邮袋/保险箱）
                    let dropped = {
                        let vp = self.players.get_mut(vid).unwrap();
                        let pick_idx = vp
                            .loot
                            .iter()
                            .position(|i| matches!(i.kind, LootKind::Purse(_)))
                            .or_else(|| if vp.loot.is_empty() { None } else { Some(0) });
                        pick_idx.map(|i| vp.loot.remove(i))
                    };
                    let mut loot_note = String::new();
                    if let Some(item) = dropped {
                        if shooter_ch == Character::Cheyenne && matches!(item.kind, LootKind::Purse(_)) {
                            let val = item.kind.score_value();
                            self.players.get_mut(actor_id).unwrap().loot.push(item);
                            events.push(NewEvent {
                                event_type: "purse_stolen".into(),
                                actor_id: Some(actor_id.into()),
                                payload: json!({ "value": val }),
                                visibility: VisibilityScope::Players {
                                    targets: vec![actor_id.into()],
                                },
                            });
                            loot_note = "并直接抢走 1 个钱袋".into();
                        } else {
                            let lbl = item.kind.public_label();
                            self.map_loot.entry(loc_key(v_loc)).or_default().push(item);
                            loot_note = format!("并打落 {lbl}");
                        }
                    }

                    // 计算击退方向（同层相邻车厢）
                    let knock_dests = self.valid_knockback_dests(v_loc);
                    events.push(NewEvent {
                        event_type: "punch_landed".into(),
                        actor_id: Some(actor_id.into()),
                        payload: json!({
                            "victim": v_name,
                            "victim_id": vid,
                            "loot_note": loot_note,
                            "from_level": loc_key(v_loc),
                            "token_asset": self.portrait_asset_of(vid),
                            "title": format!("{actor_name} 拳击"),
                            "detail": format!("{actor_name} 拳击命中 {v_name}{loot_note}"),
                        }),
                        visibility: VisibilityScope::Public,
                    });
                    if knock_dests.is_empty() {
                        self.summary = format!("{actor_name} 拳击命中 {v_name}{loot_note}！");
                    } else if knock_dests.len() == 1 {
                        let dest = knock_dests[0].location;
                        self.apply_move_to(
                            actor_id,
                            MoveMode::PunchKnockback,
                            Some(vid.clone()),
                            dest,
                            rng,
                            events,
                        );
                        self.summary = format!(
                            "{actor_name} 拳击 {v_name}{loot_note}，将其击退至 {}！",
                            self.loc_label(dest)
                        );
                    } else {
                        self.summary = format!("{actor_name} 拳击 {v_name}{loot_note}！请选择击退方向。");
                        self.pending = Some(Pending::Move {
                            actor_id: actor_id.into(),
                            mode: MoveMode::PunchKnockback,
                            victim_id: Some(vid.clone()),
                            dests: knock_dests,
                        });
                    }
                }
            }
            TargetMode::MarshalArrest => {
                if let Some(vid) = targets.first() {
                    let prison = self.prison_car.unwrap_or(self.num_cars - 1);
                    let from_loc = self.players[vid].location;
                    let newly_wanted = {
                        let vp = self.players.get_mut(vid).unwrap();
                        vp.imprisoned = true;
                        vp.location = Location {
                            zone: ZoneKind::Car(prison),
                            floor: Floor::Inside,
                        };
                        let nw = !vp.wanted_captured;
                        vp.wanted_captured = true;
                        nw
                    };
                    if newly_wanted {
                        self.players.get_mut(actor_id).unwrap().captured_wanteds += 1;
                    }
                    self.summary = format!(
                        "{actor_name} 逮捕 {} 押入囚车{}！",
                        self.seat_name(vid),
                        if newly_wanted { "并收缴 $500 通缉令" } else { "" }
                    );
                    let cell = Location {
                        zone: ZoneKind::Car(prison),
                        floor: Floor::Inside,
                    };
                    events.push(NewEvent {
                        event_type: "bandit_arrested".into(),
                        actor_id: Some(actor_id.into()),
                        payload: json!({
                            "victim": self.seat_name(vid),
                            "victim_id": vid,
                            "wanted_seized": newly_wanted,
                            "from_level": loc_key(from_loc),
                            "to_level": loc_key(cell),
                            "mover_id": vid,
                            "token_asset": self.portrait_asset_of(vid),
                            "title": format!("{actor_name} 逮捕"),
                            "detail": self.summary,
                        }),
                        visibility: VisibilityScope::Public,
                    });
                }
            }
        }
    }

    /// 执行单件战利品或人质拾取结算。
    pub fn apply_rob_option(
        &mut self,
        actor_id: &str,
        opt: &RobOption,
        events: &mut Vec<NewEvent>,
    ) {
        let loc = self.players[actor_id].location;
        let actor_name = self.seat_name(actor_id).to_string();

        if let Some(h) = opt.hostage {
            if let Some(pos) = self.stagecoach_hostages.iter().position(|x| *x == h) {
                self.stagecoach_hostages.remove(pos);
                self.players.get_mut(actor_id).unwrap().hostages.push(h);
                if h == HostageKind::Poodle {
                    self.give_bullet(actor_id, None, BulletWound::Normal, events);
                }
                self.summary = format!("{actor_name} 在驿马车绑架了「{}」(${})！", h.name(), h.base_value());
                events.push(NewEvent {
                    event_type: "hostage_taken".into(),
                    actor_id: Some(actor_id.into()),
                    payload: json!({
                        "hostage": h.name(),
                        "value": h.base_value(),
                        "card_asset": h.asset_id(),
                        "from_level": "sc_in",
                        "mover_id": actor_id,
                        "token_asset": self.portrait_asset_of(actor_id),
                        "title": format!("{actor_name} 绑架"),
                        "detail": self.summary,
                    }),
                    visibility: VisibilityScope::Public,
                });
            }
            return;
        }

        if let Some(idx) = opt.loot_index {
            let key = loc_key(loc);
            let item = self
                .map_loot
                .get_mut(&key)
                .and_then(|list| if idx < list.len() { Some(list.remove(idx)) } else { None });
            if let Some(item) = item {
                let pub_lbl = item.kind.public_label().to_string();
                let card_asset = item.kind.asset_id();
                match item.kind {
                    LootKind::WhiskeyNormal => {
                        self.players.get_mut(actor_id).unwrap().whiskey_normal += 1;
                    }
                    LootKind::WhiskeyOld => {
                        self.players.get_mut(actor_id).unwrap().whiskey_old += 1;
                    }
                    LootKind::Purse(val) => {
                        self.players.get_mut(actor_id).unwrap().loot.push(item);
                        events.push(NewEvent {
                            event_type: "purse_looted".into(),
                            actor_id: Some(actor_id.into()),
                            payload: json!({ "value": val }),
                            visibility: VisibilityScope::Players {
                                targets: vec![actor_id.into()],
                            },
                        });
                    }
                    _ => {
                        self.players.get_mut(actor_id).unwrap().loot.push(item);
                    }
                }
                self.summary = format!("{actor_name} 在 {} 劫掠了 {pub_lbl}！", self.loc_label(loc));
                events.push(NewEvent {
                    event_type: "loot_robbed".into(),
                    actor_id: Some(actor_id.into()),
                    payload: json!({
                        "loot": pub_lbl,
                        "location": self.loc_label(loc),
                        "from_level": key,
                        "card_asset": card_asset,
                        "mover_id": actor_id,
                        "token_asset": self.portrait_asset_of(actor_id),
                        "title": format!("{actor_name} 劫掠"),
                        "detail": self.summary,
                    }),
                    visibility: VisibilityScope::Public,
                });
            }
        }
    }

    /// 轮末事件结算，并在第 5 轮结束后触发终局计分。
    fn finish_round(&mut self, rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        let ev = self
            .current_round_card()
            .map(|r| r.event)
            .unwrap_or(RoundEvent::None);
        let seat_ids: Vec<String> = self.seats.iter().map(|s| s.actor_id.clone()).collect();
        let last_car = self.num_cars - 1;

        match ev {
            RoundEvent::None => {}
            RoundEvent::AngryMarshal => {
                // 警长向车头车顶开火并向车尾移动 1 节
                let mcar = self.npc_marshal_car.unwrap_or(0);
                for sid in &seat_ids {
                    if !self.players[sid].character.is_marshal()
                        && self.players[sid].location
                            == (Location {
                                zone: ZoneKind::Car(mcar),
                                floor: Floor::Roof,
                            })
                    {
                        self.give_bullet(sid, None, BulletWound::Normal, events);
                    }
                }
                if let Some(mc) = self.npc_marshal_car {
                    let next = (mc + 1).min(last_car);
                    self.npc_marshal_car = Some(next);
                }
            }
            RoundEvent::SwivelArm => {
                // 车顶所有非警长匪徒被扫至车尾车顶
                for sid in &seat_ids {
                    if let Some(p) = self.players.get_mut(sid)
                        && !p.character.is_marshal()
                        && matches!(p.location.zone, ZoneKind::Car(_))
                        && p.location.floor == Floor::Roof
                    {
                        p.location.zone = ZoneKind::Car(last_car);
                    }
                }
            }
            RoundEvent::Braking => {
                // 车顶所有匪徒惯性向车头滑移 1 节
                for sid in &seat_ids {
                    if let Some(p) = self.players.get_mut(sid)
                        && !p.character.is_marshal()
                        && let ZoneKind::Car(c) = p.location.zone
                        && p.location.floor == Floor::Roof
                        && c > 0
                    {
                        p.location.zone = ZoneKind::Car(c - 1);
                    }
                }
            }
            RoundEvent::TakeItAll => {
                let mcar = self
                    .npc_marshal_car
                    .or_else(|| {
                        self.marshal_player_id.as_ref().and_then(|id| {
                            match self.players[id].location.zone {
                                ZoneKind::Car(c) => Some(c),
                                ZoneKind::Stagecoach => Some(0),
                            }
                        })
                    })
                    .unwrap_or(0);
                self.add_map_loot(
                    Location {
                        zone: ZoneKind::Car(mcar),
                        floor: Floor::Inside,
                    },
                    LootKind::Jewel,
                );
            }
            RoundEvent::PassengersRebellion => {
                for sid in &seat_ids {
                    let hit = !self.players[sid].character.is_marshal()
                        && matches!(self.players[sid].location.zone, ZoneKind::Car(_))
                        && self.players[sid].location.floor == Floor::Inside
                        && !self.players[sid].imprisoned;
                    if hit {
                        self.give_bullet(sid, None, BulletWound::Normal, events);
                    }
                }
            }
            RoundEvent::Pickpocketing => {
                for sid in &seat_ids {
                    if self.players[sid].character.is_marshal() {
                        continue;
                    }
                    let loc = self.players[sid].location;
                    let alone = seat_ids
                        .iter()
                        .filter(|other| self.players[*other].location == loc)
                        .count()
                        == 1;
                    if alone {
                        self.next_id += 1;
                        let item = LootItem {
                            id: format!("lp{:03}", self.next_id),
                            kind: LootKind::Purse(250),
                        };
                        self.players.get_mut(sid).unwrap().loot.push(item);
                        events.push(NewEvent {
                            event_type: "purse_bonus".into(),
                            actor_id: Some(sid.clone()),
                            payload: json!({ "value": 250 }),
                            visibility: VisibilityScope::Players {
                                targets: vec![sid.clone()],
                            },
                        });
                    }
                }
            }
            RoundEvent::MarshalsRevenge => {
                for sid in &seat_ids {
                    if !self.players[sid].character.is_marshal()
                        && self.players[sid].location
                            == (Location {
                                zone: ZoneKind::Car(0),
                                floor: Floor::Roof,
                            })
                    {
                        let best_purse = self.players[sid]
                            .loot
                            .iter()
                            .enumerate()
                            .filter_map(|(i, it)| match it.kind {
                                LootKind::Purse(v) => Some((i, v)),
                                _ => None,
                            })
                            .max_by_key(|&(_, v)| v)
                            .map(|(i, _)| i);
                        if let Some(idx) = best_purse {
                            self.players.get_mut(sid).unwrap().loot.remove(idx);
                        }
                    }
                }
            }
            RoundEvent::HostageOfConductor => {
                for sid in &seat_ids {
                    if !self.players[sid].character.is_marshal()
                        && self.players[sid].location.zone == ZoneKind::Car(0)
                    {
                        self.next_id += 1;
                        self.players.get_mut(sid).unwrap().loot.push(LootItem {
                            id: format!("lp{:03}", self.next_id),
                            kind: LootKind::MailBag(250),
                        });
                    }
                }
            }
            RoundEvent::StagecoachRush => {
                if self.mode.has_stagecoach() && self.stagecoach_pos + 1 < self.num_cars {
                    self.stagecoach_pos += 1;
                }
                if let Some(sg) = self.shotgun_loc {
                    for sid in &seat_ids {
                        if !self.players[sid].character.is_marshal() && self.players[sid].location == sg {
                            self.give_bullet(sid, None, BulletWound::Normal, events);
                        }
                    }
                }
            }
            RoundEvent::WhiskeyParty => {
                for sid in &seat_ids {
                    if let Some(p) = self.players.get_mut(sid)
                        && !p.character.is_marshal()
                        && p.location.floor == Floor::Inside
                        && p.whiskey_normal < 2
                    {
                        p.whiskey_normal += 1;
                    }
                }
            }
            RoundEvent::StationStagecoach => {
                for sid in &seat_ids {
                    if !self.players[sid].character.is_marshal()
                        && self.players[sid].location.zone == ZoneKind::Stagecoach
                    {
                        self.next_id += 1;
                        self.players.get_mut(sid).unwrap().loot.push(LootItem {
                            id: format!("lp{:03}", self.next_id),
                            kind: LootKind::MailBag(300),
                        });
                    }
                }
            }
            RoundEvent::PrisonBreak => {
                for sid in &seat_ids {
                    if let Some(p) = self.players.get_mut(sid)
                        && p.imprisoned
                    {
                        p.imprisoned = false;
                        p.location.floor = Floor::Roof;
                    }
                }
            }
            RoundEvent::MarshalFury => {
                let m_zone = self
                    .marshal_player_id
                    .as_ref()
                    .map(|id| self.players[id].location.zone)
                    .or_else(|| self.npc_marshal_car.map(ZoneKind::Car));
                if let Some(mz) = m_zone {
                    for sid in &seat_ids {
                        if !self.players[sid].character.is_marshal() && self.players[sid].location.zone == mz {
                            self.give_bullet(sid, None, BulletWound::Normal, events);
                        }
                    }
                }
            }
            RoundEvent::StationPrison => {
                for sid in &seat_ids {
                    if let Some(p) = self.players.get_mut(sid)
                        && p.imprisoned
                        && !p.loot.is_empty()
                    {
                        p.loot.pop();
                    }
                }
            }
        }

        if ev != RoundEvent::None {
            let round_card = self.current_round_card();
            events.push(NewEvent {
                event_type: "round_event_resolved".into(),
                actor_id: None,
                payload: json!({
                    "round_num": self.round_num,
                    "event": ev.label(),
                    "card_asset": round_card.map(|card| card.asset_id.clone()),
                    "title": ev.label(),
                    "detail": round_card.map(|card| card.detail.clone()).unwrap_or_default(),
                }),
                visibility: VisibilityScope::Public,
            });
        }

        if self.round_num >= 5 {
            self.finish_game(events);
        } else {
            self.round_num += 1;
            self.first_seat_idx = (self.first_seat_idx + 1) % self.seats.len();
            self.start_round(rng, events);
        }
    }

    /// 评估单个警长目标是否已达成。
    pub fn marshal_goal_done(&self, goal: MarshalGoalKind) -> bool {
        let marshal = self
            .marshal_player_id
            .as_ref()
            .and_then(|id| self.players.get(id));
        match goal {
            MarshalGoalKind::CaptureBandit(ch) => self
                .players
                .values()
                .any(|p| p.character == ch && p.wanted_captured),
            MarshalGoalKind::ProtectStrongbox => self
                .map_loot
                .values()
                .flatten()
                .any(|i| matches!(i.kind, LootKind::Strongbox)),
            MarshalGoalKind::ProtectMailBag => self
                .map_loot
                .values()
                .flatten()
                .any(|i| matches!(i.kind, LootKind::MailBag(_))),
            MarshalGoalKind::FireFourShots => marshal.is_some_and(|m| m.bullets_fired >= 4),
            MarshalGoalKind::ArrestTwoBandits => marshal.is_some_and(|m| m.captured_wanteds >= 2),
            MarshalGoalKind::NeverPunched => marshal.is_some_and(|m| m.times_punched == 0),
            MarshalGoalKind::AtMostOneShot => marshal.is_some_and(|m| m.times_shot <= 1),
        }
    }

    /// 计算警长当前已完成目标数。
    pub fn marshal_goals_completed(&self) -> usize {
        self.marshal_goals
            .iter()
            .filter(|g| self.marshal_goal_done(**g))
            .count()
    }

    /// 计算每名匪徒的终局完整身家（含隐藏钱袋、人质加成、同伴义气赏金与神枪手 $1000）。
    pub fn final_scores(&self) -> (BTreeMap<String, u32>, Vec<String>) {
        let max_shots = self
            .players
            .values()
            .filter(|p| !p.character.is_marshal())
            .map(|p| p.bullets_fired)
            .max()
            .unwrap_or(0);
        let gunslingers: Vec<String> = if max_shots > 0 {
            self.seats
                .iter()
                .filter(|s| {
                    let p = &self.players[&s.actor_id];
                    !p.character.is_marshal() && p.bullets_fired == max_shots
                })
                .map(|s| s.actor_id.clone())
                .collect()
        } else {
            Vec::new()
        };

        let mut scores = BTreeMap::new();
        for seat in &self.seats {
            let p = &self.players[&seat.actor_id];
            if p.character.is_marshal() {
                let done = self.marshal_goals_completed() as u32;
                let total = done * 800 + p.captured_wanteds * 500;
                scores.insert(seat.actor_id.clone(), total);
                continue;
            }
            let mut total: u32 = p.loot.iter().map(|i| i.kind.score_value()).sum();
            for h in &p.hostages {
                total += h.base_value();
                total += match h {
                    HostageKind::PokerPlayer => p.purse_count() * 150,
                    HostageKind::Photographer => p.jewel_count() * 200,
                    HostageKind::Banker => {
                        if p.strongbox_count() > 0 {
                            250
                        } else {
                            0
                        }
                    }
                    HostageKind::Teacher => {
                        if p.times_shot == 0 {
                            200
                        } else {
                            0
                        }
                    }
                    HostageKind::Countess => {
                        if p.location.zone == ZoneKind::Car(0)
                            || p.location.zone == ZoneKind::Stagecoach
                        {
                            300
                        } else {
                            0
                        }
                    }
                    _ => 0,
                };
            }
            if p.partner_freed {
                total += 500;
            }
            if gunslingers.contains(&seat.actor_id) {
                total += 1000;
            }
            scores.insert(seat.actor_id.clone(), total);
        }
        (scores, gunslingers)
    }

    /// 终局翻开全部钱袋、判定警长或匪徒胜者并生成 `VictoryResult`。
    fn finish_game(&mut self, events: &mut Vec<NewEvent>) {
        self.stage = Stage::Over;
        self.pending = None;
        let (scores, gunslingers) = self.final_scores();

        // 警匪风云规则：若玩家警长达成 ≥ 4 项个人目标，警长单独大获全胜！
        let marshal_wins = self
            .marshal_player_id
            .as_ref()
            .filter(|_| self.marshal_goals_completed() >= 4)
            .cloned();

        let (winners, summary) = if let Some(mid) = marshal_wins {
            let done = self.marshal_goals_completed();
            let msg = format!(
                "终局！山姆警长（{}）达成 {done}/5 项执法目标，成功粉碎列车劫案独自获胜！",
                self.seat_name(&mid)
            );
            (vec![mid], msg)
        } else {
            let best = self
                .seats
                .iter()
                .filter(|s| !self.players[&s.actor_id].character.is_marshal())
                .filter_map(|s| scores.get(&s.actor_id).copied())
                .max()
                .unwrap_or(0);
            let winners: Vec<String> = self
                .seats
                .iter()
                .filter(|s| {
                    !self.players[&s.actor_id].character.is_marshal()
                        && scores.get(&s.actor_id).copied() == Some(best)
                })
                .map(|s| s.actor_id.clone())
                .collect();
            let wnames: Vec<&str> = winners.iter().map(|id| self.seat_name(id)).collect();
            let gun_note = if gunslingers.is_empty() {
                String::new()
            } else {
                let gnames: Vec<&str> = gunslingers.iter().map(|id| self.seat_name(id)).collect();
                format!("（神枪手 +$1000：{}）", gnames.join("、"))
            };
            let msg = format!(
                "五轮大劫案落幕！{} 以 ${best} 身家夺冠！{gun_note}",
                wnames.join("、")
            );
            (winners, msg)
        };

        self.summary = summary.clone();
        self.outcome = Some(VictoryResult {
            winning_teams: Vec::new(),
            winner_ids: winners.clone(),
            reason: "colt_express_finished".into(),
            summary: summary.clone(),
        });
        events.push(NewEvent {
            event_type: "game_finished".into(),
            actor_id: None,
            payload: json!({
                "winners": winners,
                "scores": scores,
                "summary": summary,
            }),
            visibility: VisibilityScope::Public,
        });
    }

    // ==================== 合法目的地与目标查询 ====================

    /// 匪徒执行「移动」的合法落点（车内 1 格，车顶 1–3 格；梅可斜移相邻层；驿马车顶可跃回并排列车顶）。
    pub fn valid_bandit_moves(&self, ps: &PlayerState, _allow_stagecoach_inside: bool) -> Vec<DestOption> {
        let mut set = BTreeSet::new();
        match ps.location.zone {
            ZoneKind::Car(c) => {
                let range = if ps.location.floor == Floor::Roof { 3 } else { 1 };
                for step in 1..=range {
                    if c >= step {
                        set.insert(Location {
                            zone: ZoneKind::Car(c - step),
                            floor: ps.location.floor,
                        });
                    }
                    if c + step < self.num_cars {
                        set.insert(Location {
                            zone: ZoneKind::Car(c + step),
                            floor: ps.location.floor,
                        });
                    }
                }
                // 梅专属能力：移动可斜向抵达相邻车厢另一楼层
                if ps.character == Character::Mei {
                    let other_f = ps.location.floor.flip();
                    if c >= 1 {
                        set.insert(Location {
                            zone: ZoneKind::Car(c - 1),
                            floor: other_f,
                        });
                    }
                    if c + 1 < self.num_cars {
                        set.insert(Location {
                            zone: ZoneKind::Car(c + 1),
                            floor: other_f,
                        });
                    }
                }
                // 车马飞渡：在并排车厢车顶时，可直接跃上驿马车车顶
                if self.mode.has_stagecoach()
                    && ps.location.floor == Floor::Roof
                    && c == self.stagecoach_pos
                {
                    set.insert(Location {
                        zone: ZoneKind::Stagecoach,
                        floor: Floor::Roof,
                    });
                }
            }
            ZoneKind::Stagecoach => {
                // 从驿马车顶可跃回并排火车车顶
                if ps.location.floor == Floor::Roof {
                    set.insert(Location {
                        zone: ZoneKind::Car(self.stagecoach_pos),
                        floor: Floor::Roof,
                    });
                }
            }
        }
        self.make_dest_options(set)
    }

    /// 匪徒执行「上下层」的合法落点（受驿马车霰弹枪守卫阻挡；梅可斜向换层）。
    pub fn valid_floor_moves(&self, ps: &PlayerState) -> Vec<DestOption> {
        let mut set = BTreeSet::new();
        let flipped = Location {
            zone: ps.location.zone,
            floor: ps.location.floor.flip(),
        };
        // 霰弹枪守卫守在驿马车顶时，阻挡从驿马车顶直接钻进驿马车厢
        let blocked_by_shotgun = ps.location
            == (Location {
                zone: ZoneKind::Stagecoach,
                floor: Floor::Roof,
            })
            && self.shotgun_loc == Some(ps.location);
        if !blocked_by_shotgun {
            set.insert(flipped);
        }
        if ps.character == Character::Mei
            && let ZoneKind::Car(c) = ps.location.zone
        {
            let other_f = ps.location.floor.flip();
            if c >= 1 {
                set.insert(Location {
                    zone: ZoneKind::Car(c - 1),
                    floor: other_f,
                });
            }
            if c + 1 < self.num_cars {
                set.insert(Location {
                    zone: ZoneKind::Car(c + 1),
                    floor: other_f,
                });
            }
        }
        self.make_dest_options(set)
    }

    /// 《车马飞渡》「骑乘」合法落点：车内疾驰 1–3 节或往返并排驿马车！
    pub fn valid_ride_moves(&self, ps: &PlayerState) -> Vec<DestOption> {
        let mut set = BTreeSet::new();
        match ps.location.zone {
            ZoneKind::Car(c) => {
                for step in 1..=3 {
                    if c >= step {
                        set.insert(Location {
                            zone: ZoneKind::Car(c - step),
                            floor: Floor::Inside,
                        });
                    }
                    if c + step < self.num_cars {
                        set.insert(Location {
                            zone: ZoneKind::Car(c + step),
                            floor: Floor::Inside,
                        });
                    }
                }
                if self.mode.has_stagecoach() {
                    set.insert(Location {
                        zone: ZoneKind::Stagecoach,
                        floor: Floor::Roof,
                    });
                    if self.shotgun_loc
                        != Some(Location {
                            zone: ZoneKind::Stagecoach,
                            floor: Floor::Roof,
                        })
                    {
                        set.insert(Location {
                            zone: ZoneKind::Stagecoach,
                            floor: Floor::Inside,
                        });
                    }
                }
            }
            ZoneKind::Stagecoach => {
                // 从驿马车策马跃回并排及相邻车厢内部
                for dc in [-1isize, 0, 1] {
                    let nc = self.stagecoach_pos as isize + dc;
                    if nc >= 0 && (nc as usize) < self.num_cars {
                        set.insert(Location {
                            zone: ZoneKind::Car(nc as usize),
                            floor: Floor::Inside,
                        });
                    }
                }
            }
        }
        self.make_dest_options(set)
    }

    /// NPC 警长可移动至相邻车厢内部。
    pub fn valid_npc_marshal_moves(&self) -> Vec<DestOption> {
        let mut set = BTreeSet::new();
        if let Some(c) = self.npc_marshal_car {
            if c >= 1 {
                set.insert(Location {
                    zone: ZoneKind::Car(c - 1),
                    floor: Floor::Inside,
                });
            }
            if c + 1 < self.num_cars {
                set.insert(Location {
                    zone: ZoneKind::Car(c + 1),
                    floor: Floor::Inside,
                });
            }
        }
        self.make_dest_options(set)
    }

    /// 玩家警长移动/奔袭/策马的合法落点。
    pub fn valid_marshal_moves(
        &self,
        ps: &PlayerState,
        range: usize,
        allow_stagecoach: bool,
    ) -> Vec<DestOption> {
        let mut set = BTreeSet::new();
        match ps.location.zone {
            ZoneKind::Car(c) => {
                for step in 1..=range {
                    if c >= step {
                        set.insert(Location {
                            zone: ZoneKind::Car(c - step),
                            floor: ps.location.floor,
                        });
                    }
                    if c + step < self.num_cars {
                        set.insert(Location {
                            zone: ZoneKind::Car(c + step),
                            floor: ps.location.floor,
                        });
                    }
                }
                if allow_stagecoach && self.mode.has_stagecoach() {
                    set.insert(Location {
                        zone: ZoneKind::Stagecoach,
                        floor: Floor::Roof,
                    });
                }
            }
            ZoneKind::Stagecoach => {
                set.insert(Location {
                    zone: ZoneKind::Car(self.stagecoach_pos),
                    floor: Floor::Inside,
                });
                set.insert(Location {
                    zone: ZoneKind::Car(self.stagecoach_pos),
                    floor: Floor::Roof,
                });
            }
        }
        self.make_dest_options(set)
    }

    /// 拳击击退合法落点（同层相邻车厢）。
    pub fn valid_knockback_dests(&self, v_loc: Location) -> Vec<DestOption> {
        let mut set = BTreeSet::new();
        match v_loc.zone {
            ZoneKind::Car(c) => {
                if c >= 1 {
                    set.insert(Location {
                        zone: ZoneKind::Car(c - 1),
                        floor: v_loc.floor,
                    });
                }
                if c + 1 < self.num_cars {
                    set.insert(Location {
                        zone: ZoneKind::Car(c + 1),
                        floor: v_loc.floor,
                    });
                }
            }
            ZoneKind::Stagecoach => {
                set.insert(Location {
                    zone: ZoneKind::Car(self.stagecoach_pos),
                    floor: v_loc.floor,
                });
            }
        }
        self.make_dest_options(set)
    }

    /// 将位置集合转换为带素材与说明的牌桌选项列表。
    fn make_dest_options(&self, locs: BTreeSet<Location>) -> Vec<DestOption> {
        locs.into_iter()
            .map(|location| DestOption {
                code: loc_key(location),
                label: self.loc_label(location),
                asset_id: self.car_asset(location.zone).into(),
                detail: self.location_summary(location),
                location,
            })
            .collect()
    }

    /// 拼接某位置上的人员与战利品中文概要。
    pub fn location_summary(&self, loc: Location) -> String {
        let who: Vec<&str> = self
            .seats
            .iter()
            .filter(|s| self.players.get(&s.actor_id).is_some_and(|p| p.location == loc))
            .map(|s| s.display_name.as_str())
            .collect();
        let loot_cnt = self.map_loot.get(&loc_key(loc)).map(Vec::len).unwrap_or(0);
        let mut parts = Vec::new();
        if !who.is_empty() {
            parts.push(format!("在场：{}", who.join("、")));
        }
        if self.npc_marshal_car.is_some_and(|c| {
            loc == Location {
                zone: ZoneKind::Car(c),
                floor: Floor::Inside,
            }
        }) {
            parts.push("NPC警长在此".into());
        }
        if self.shotgun_loc == Some(loc) {
            parts.push("霰弹枪守卫在此".into());
        }
        if loot_cnt > 0 {
            parts.push(format!("战利品 {loot_cnt} 件"));
        }
        if loc
            == (Location {
                zone: ZoneKind::Stagecoach,
                floor: Floor::Inside,
            })
            && !self.stagecoach_hostages.is_empty()
        {
            parts.push(format!("人质 {} 名", self.stagecoach_hostages.len()));
        }
        if parts.is_empty() {
            "空无一人".into()
        } else {
            parts.join(" · ")
        }
    }

    /// 查询射击合法目标列表（自动应用贝尔魅力护体与图科穿层射击）。
    pub fn valid_shoot_targets(&self, actor_id: &str, ps: &PlayerState) -> Vec<String> {
        let mut raw = BTreeSet::new();
        let my_loc = ps.location;
        match my_loc.zone {
            ZoneKind::Car(c) => {
                if my_loc.floor == Floor::Inside {
                    // 车内射相邻车厢内所有人
                    for adj in [c.checked_sub(1), if c + 1 < self.num_cars { Some(c + 1) } else { None }] {
                        if let Some(ac) = adj {
                            for s in &self.seats {
                                if s.actor_id != actor_id
                                    && self.players[&s.actor_id].location
                                        == (Location {
                                            zone: ZoneKind::Car(ac),
                                            floor: Floor::Inside,
                                        })
                                {
                                    raw.insert(s.actor_id.clone());
                                }
                            }
                        }
                    }
                } else {
                    // 车顶沿左/右两个方向寻找视野内最近车厢车顶的所有人
                    for dir in [-1isize, 1isize] {
                        let mut cur = c as isize + dir;
                        while cur >= 0 && (cur as usize) < self.num_cars {
                            let found: Vec<String> = self
                                .seats
                                .iter()
                                .filter(|s| {
                                    s.actor_id != actor_id
                                        && self.players[&s.actor_id].location
                                            == (Location {
                                                zone: ZoneKind::Car(cur as usize),
                                                floor: Floor::Roof,
                                            })
                                })
                                .map(|s| s.actor_id.clone())
                                .collect();
                            if !found.is_empty() {
                                for f in found {
                                    raw.insert(f);
                                }
                                break;
                            }
                            cur += dir;
                        }
                    }
                }
                // 车马飞渡：并排车厢与驿马车同层互射
                if self.mode.has_stagecoach() && c == self.stagecoach_pos {
                    for s in &self.seats {
                        if s.actor_id != actor_id
                            && self.players[&s.actor_id].location
                                == (Location {
                                    zone: ZoneKind::Stagecoach,
                                    floor: my_loc.floor,
                                })
                        {
                            raw.insert(s.actor_id.clone());
                        }
                    }
                }
            }
            ZoneKind::Stagecoach => {
                // 驿马车可射并排火车同层
                for s in &self.seats {
                    if s.actor_id != actor_id
                        && self.players[&s.actor_id].location
                            == (Location {
                                zone: ZoneKind::Car(self.stagecoach_pos),
                                floor: my_loc.floor,
                            })
                    {
                        raw.insert(s.actor_id.clone());
                    }
                }
            }
        }
        // 图科专属技能：穿透地板/车顶射击同车厢另一楼层！
        if ps.character == Character::Tuco {
            let flipped = Location {
                zone: my_loc.zone,
                floor: my_loc.floor.flip(),
            };
            for s in &self.seats {
                if s.actor_id != actor_id && self.players[&s.actor_id].location == flipped {
                    raw.insert(s.actor_id.clone());
                }
            }
        }
        // 警长专属：不可射其他不存在的警长，且贝尔护体仅对匪徒生效
        let list: Vec<String> = raw.into_iter().collect();
        self.apply_belle_protection(ps.character, list)
    }

    /// 查询拳击合法目标（同位置其他玩家，应用贝尔护体）。
    pub fn valid_punch_targets(&self, actor_id: &str, ps: &PlayerState) -> Vec<String> {
        let list: Vec<String> = self
            .seats
            .iter()
            .filter(|s| s.actor_id != actor_id && self.players[&s.actor_id].location == ps.location)
            .map(|s| s.actor_id.clone())
            .collect();
        self.apply_belle_protection(ps.character, list)
    }

    /// 查询警长逮捕合法目标（同车厢内或同层未被囚禁的匪徒）。
    pub fn valid_arrest_targets(&self, actor_id: &str, ps: &PlayerState) -> Vec<String> {
        self.seats
            .iter()
            .filter(|s| {
                s.actor_id != actor_id
                    && !self.players[&s.actor_id].character.is_marshal()
                    && !self.players[&s.actor_id].imprisoned
                    && self.players[&s.actor_id].location.zone == ps.location.zone
            })
            .map(|s| s.actor_id.clone())
            .collect()
    }

    /// 贝尔魅力护体过滤：只要候选列表含非贝尔目标，且攻击者是匪徒，则移出贝尔。
    fn apply_belle_protection(&self, attacker: Character, targets: Vec<String>) -> Vec<String> {
        if attacker.is_marshal() || targets.len() <= 1 {
            return targets;
        }
        let non_belle: Vec<String> = targets
            .iter()
            .filter(|id| self.players[*id].character != Character::Belle)
            .cloned()
            .collect();
        if non_belle.is_empty() {
            targets
        } else {
            non_belle
        }
    }

    /// 查询当前位置可劫掠的战利品与人质选项（按公开种类去重，不泄露钱袋面额）。
    pub fn valid_rob_options(&self, ps: &PlayerState) -> Vec<RobOption> {
        let mut opts = Vec::new();
        let mut seen_kind = BTreeSet::new();
        if let Some(items) = self.map_loot.get(&loc_key(ps.location)) {
            for (idx, item) in items.iter().enumerate() {
                let code = item.kind.public_code();
                if seen_kind.insert(code.to_string()) {
                    opts.push(RobOption {
                        code: format!("loot_{code}"),
                        label: item.kind.public_label().into(),
                        asset_id: item.kind.asset_id().into(),
                        detail: match item.kind {
                            LootKind::Purse(_) => "钱袋面额 $250–$500，拾取后仅你可见，终局翻开。".into(),
                            LootKind::Jewel => "明面价值 $500 红宝石。".into(),
                            LootKind::Strongbox => "明面价值 $1000 火车保险箱！".into(),
                            LootKind::MailBag(v) => format!("明面价值 ${v} 警长邮袋。"),
                            LootKind::WhiskeyNormal => "普通威士忌：喝掉立即补抽 2 张手牌。".into(),
                            LootKind::WhiskeyOld => "陈年威士忌：喝掉后本回合连出两张行动牌。".into(),
                        },
                        loot_index: Some(idx),
                        hostage: None,
                    });
                }
            }
        }
        // 在驿马车车厢内时，可额外绑架 1 名车厢内人质
        if ps.location
            == (Location {
                zone: ZoneKind::Stagecoach,
                floor: Floor::Inside,
            })
            && let Some(&h) = self.stagecoach_hostages.first()
        {
            opts.push(RobOption {
                code: format!("hostage_{}", h.asset_id()),
                label: format!("绑架{}", h.name()),
                asset_id: h.asset_id().into(),
                detail: h.detail().into(),
                loot_index: None,
                hostage: Some(h),
            });
        }
        opts
    }
}
