//! 柯尔特快车卡牌、角色、回合牌与双扩展定义
//!
//! 职责：
//!   1. 定义原版、《车马飞渡》与《警匪风云》全部角色、行动牌、战利品、人质、警长目标与回合牌。
//!   2. 统一维护所有牌面文案、素材键名与牌库构筑逻辑，确保与 `ui_schema.json` 严格对齐。

use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use plugin_sdk::PluginRng;
use serde::{Deserialize, Serialize};

/// 建房时选择的玩法模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameMode {
    /// 经典原版基础规则。
    Base,
    /// 基础版 + 《车马飞渡》（驿马车、霰弹枪守卫、骏马骑乘、人质、威士忌）。
    Stagecoach,
    /// 基础版 + 《警匪风云》（玩家扮演双枪警长、囚车、通缉令、奇思妙想、邮袋）。
    Marshal,
    /// 完整双扩展合集（同时启用《车马飞渡》与《警匪风云》）。
    Full,
}

impl GameMode {
    /// 从模式编码解析模式枚举。
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "base" => Some(Self::Base),
            "stagecoach" => Some(Self::Stagecoach),
            "marshal" => Some(Self::Marshal),
            "full" => Some(Self::Full),
            _ => None,
        }
    }

    /// 协议编码。
    pub const fn code(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Stagecoach => "stagecoach",
            Self::Marshal => "marshal",
            Self::Full => "full",
        }
    }

    /// 中文显示名称。
    pub const fn label(self) -> &'static str {
        match self {
            Self::Base => "经典基础版",
            Self::Stagecoach => "车马飞渡扩展",
            Self::Marshal => "警匪风云扩展",
            Self::Full => "完整双扩展",
        }
    }

    /// 是否启用《车马飞渡》扩展。
    pub const fn has_stagecoach(self) -> bool {
        matches!(self, Self::Stagecoach | Self::Full)
    }

    /// 是否启用《警匪风云》扩展。
    pub const fn has_marshal_exp(self) -> bool {
        matches!(self, Self::Marshal | Self::Full)
    }
}

/// 参战角色（7 名匪徒 + 警匪风云可玩警长）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Character {
    /// 美女贝尔（紫）：同位置或射程内有其他目标时免受射击与拳击。
    Belle,
    /// 夏安（绿）：拳击击落钱袋时直接收入囊中。
    Cheyenne,
    /// 姜戈（黑）：射击命中额外将目标沿射击方向击退 1 节车厢。
    Django,
    /// 酒徒医生（蓝）：每轮谋划起手抽 7 张牌。
    Doc,
    /// 幽灵（白）：每轮第 1 个出牌格可暗置出牌。
    Ghost,
    /// 图科（红）：可穿透车顶/地板射击同车厢另一楼层。
    Tuco,
    /// 梅（黄）：移动或上下层可斜向一步直达相邻车厢另一楼层。
    Mei,
    /// 山姆·福特警长（橙，警匪风云玩家角色）：双枪射击与逮捕入狱。
    Marshal,
}

impl Character {
    /// 原版六名匪徒。
    pub const BASE_BANDITS: [Self; 6] = [
        Self::Belle,
        Self::Cheyenne,
        Self::Django,
        Self::Doc,
        Self::Ghost,
        Self::Tuco,
    ];

    /// 全部七名匪徒（含二扩新角色梅）。
    pub const ALL_BANDITS: [Self; 7] = [
        Self::Belle,
        Self::Cheyenne,
        Self::Django,
        Self::Doc,
        Self::Ghost,
        Self::Tuco,
        Self::Mei,
    ];

    /// 角色稳定英文代号。
    pub const fn code(self) -> &'static str {
        match self {
            Self::Belle => "belle",
            Self::Cheyenne => "cheyenne",
            Self::Django => "django",
            Self::Doc => "doc",
            Self::Ghost => "ghost",
            Self::Tuco => "tuco",
            Self::Mei => "mei",
            Self::Marshal => "marshal",
        }
    }

    /// 角色中文名称。
    pub const fn name(self) -> &'static str {
        match self {
            Self::Belle => "贝尔",
            Self::Cheyenne => "夏安",
            Self::Django => "姜戈",
            Self::Doc => "酒徒医生",
            Self::Ghost => "幽灵",
            Self::Tuco => "图科",
            Self::Mei => "梅",
            Self::Marshal => "山姆警长",
        }
    }

    /// 角色技能中文短述。
    pub const fn power_desc(self) -> &'static str {
        match self {
            Self::Belle => "魅力护体：同区或射程内有其他合法目标时，不可成为射击或拳击目标。",
            Self::Cheyenne => "顺手牵羊：拳击击落对手钱袋时，直接收入自己囊中。",
            Self::Django => "重弹击退：射击命中目标时，额外将其沿射击方向击退 1 节车厢。",
            Self::Doc => "老谋深算：每轮谋划阶段起手抽 7 张手牌（常人 6 张）。",
            Self::Ghost => "暗影鬼魅：每轮第 1 个出牌格可选择背面暗置打出行动牌。",
            Self::Tuco => "穿顶神枪：射击可穿透地板或车顶，打击同车厢另一楼层的目标。",
            Self::Mei => "轻功斜跃：移动或上下层时，可一步斜向抵达相邻车厢的另一楼层。",
            Self::Marshal => "双枪执法：可用双枪同时射击两名匪徒，并在同车厢逮捕匪徒入囚车、完成个人目标获胜。",
        }
    }

    /// 角色立绘素材键。
    pub const fn portrait_asset(self) -> &'static str {
        match self {
            Self::Belle => "char_belle",
            Self::Cheyenne => "char_cheyenne",
            Self::Django => "char_django",
            Self::Doc => "char_doc",
            Self::Ghost => "char_ghost",
            Self::Tuco => "char_tuco",
            Self::Mei => "char_mei",
            Self::Marshal => "char_marshal",
        }
    }

    /// 是否为玩家扮演的警长。
    pub const fn is_marshal(self) -> bool {
        matches!(self, Self::Marshal)
    }
}

/// 警长专属子弹带来的附加致伤效果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BulletWound {
    /// 普通中弹（仅堵塞手牌）。
    Normal,
    /// 致伤弹：本轮无法执行劫掠。
    NoRob,
    /// 致伤弹：本轮无法执行拳击。
    NoPunch,
    /// 震落弹：立即跌落至车厢内部并丢失 1 个钱袋（若有）。
    DropLoot,
}

/// 行动牌与中弹牌类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    /// 匪徒水平移动（车内 1 格，车顶 1–3 格；梅可斜移）。
    Move,
    /// 匪徒上下车顶/车内切换（梅可斜移）。
    Floor,
    /// 匪徒射击。
    Shoot,
    /// 匪徒拳击。
    Punch,
    /// 匪徒劫掠战利品/人质。
    Rob,
    /// 移动 NPC 警长（基础/车马模式使用）。
    MoveMarshal,
    /// 骑乘骏马（《车马飞渡》：列车与驿马车间换乘或车内疾驰 1–3 格）。
    Ride,
    /// 奇思妙想（《警匪风云》：复制任意基础行动或从囚车越狱/救同伴）。
    BrilliantIdea,
    /// 警长普通移动（1 格）。
    MarshalMove,
    /// 警长加速奔跑（1–2 格）。
    MarshalSprint,
    /// 警长上下车顶/车内。
    MarshalFloor,
    /// 警长双枪射击（最多 2 名目标）。
    MarshalShoot,
    /// 警长逮捕同车厢匪徒入囚车并缴获通缉令。
    MarshalArrest,
    /// 警长骑马追击（跃往驿马车或沿列车移动 1–3 格）。
    MarshalRide,
    /// 中弹卡（不可打出，堵塞手牌）。
    Bullet {
        shooter: Option<Character>,
        wound: BulletWound,
    },
}

impl ActionKind {
    /// 是否可以在谋划阶段打出。
    pub const fn is_playable(self) -> bool {
        !matches!(self, Self::Bullet { .. })
    }

    /// 行动代号（供 AI 上下文与协议使用）。
    pub const fn code(self) -> &'static str {
        match self {
            Self::Move => "move",
            Self::Floor => "floor",
            Self::Shoot => "shoot",
            Self::Punch => "punch",
            Self::Rob => "rob",
            Self::MoveMarshal => "move_marshal",
            Self::Ride => "ride",
            Self::BrilliantIdea => "brilliant_idea",
            Self::MarshalMove => "marshal_move",
            Self::MarshalSprint => "marshal_sprint",
            Self::MarshalFloor => "marshal_floor",
            Self::MarshalShoot => "marshal_shoot",
            Self::MarshalArrest => "marshal_arrest",
            Self::MarshalRide => "marshal_ride",
            Self::Bullet { .. } => "bullet",
        }
    }

    /// 私有手牌按编号区分种类，公开行动使用代号，实体编号仅供本人出牌。
    pub const fn hand_kind(self) -> u8 {
        match self {
            Self::Bullet { .. } => 0,
            Self::Move => 1,
            Self::Floor => 2,
            Self::Shoot => 3,
            Self::Punch => 4,
            Self::Rob => 5,
            Self::MoveMarshal => 6,
            Self::Ride => 7,
            Self::BrilliantIdea => 8,
            Self::MarshalMove => 9,
            Self::MarshalSprint => 10,
            Self::MarshalFloor => 11,
            Self::MarshalShoot => 12,
            Self::MarshalArrest => 13,
            Self::MarshalRide => 14,
        }
    }

    /// 中文行动名。
    pub const fn label(self) -> &'static str {
        match self {
            Self::Move => "移动",
            Self::Floor => "上下层",
            Self::Shoot => "射击",
            Self::Punch => "拳击",
            Self::Rob => "劫掠",
            Self::MoveMarshal => "调动警长",
            Self::Ride => "骑乘",
            Self::BrilliantIdea => "奇思妙想",
            Self::MarshalMove => "警长移动",
            Self::MarshalSprint => "警长奔袭",
            Self::MarshalFloor => "警长上下层",
            Self::MarshalShoot => "双枪射击",
            Self::MarshalArrest => "逮捕入狱",
            Self::MarshalRide => "警长策马",
            Self::Bullet {
                shooter: None, ..
            } => "中立中弹",
            Self::Bullet {
                shooter: Some(Character::Marshal),
                wound: BulletWound::NoRob,
            } => "警长封掠弹",
            Self::Bullet {
                shooter: Some(Character::Marshal),
                wound: BulletWound::NoPunch,
            } => "警长封拳弹",
            Self::Bullet {
                shooter: Some(Character::Marshal),
                wound: BulletWound::DropLoot,
            } => "警长震落弹",
            Self::Bullet { .. } => "中弹卡",
        }
    }

    /// 行动说明短句（悬浮提示）。
    pub const fn detail(self) -> &'static str {
        match self {
            Self::Move => "车厢内移至相邻 1 节，车顶可奔跑 1–3 节；梅可斜移相邻层。",
            Self::Floor => "在当前车厢的车内与车顶间切换；梅可斜向跨车厢换层。",
            Self::Shoot => "车内射相邻车厢，车顶沿方向射视野首个目标；图科可穿层射击。",
            Self::Punch => "攻击同车厢同层一名对手，使其掉落一件战利品并被击退 1 节。",
            Self::Rob => "拾取当前位置的一件战利品（钱袋/宝石/保险箱/邮袋/威士忌/人质）。",
            Self::MoveMarshal => "将 NPC 警长移至相邻车厢内，逼退同车厢匪徒并塞入中立子弹。",
            Self::Ride => "跃马往返列车与并行驿马车，或沿列车车厢内疾驰 1–3 节。",
            Self::BrilliantIdea => "执行任意基础行动（移动/上下层/射击/拳击/劫掠），或在囚车越狱救同伴。",
            Self::MarshalMove => "警长移至相邻 1 节车厢。",
            Self::MarshalSprint => "警长高速移动 1–2 节车厢。",
            Self::MarshalFloor => "警长在当前车厢的车内与车顶间切换。",
            Self::MarshalShoot => "警长拔出双枪，同时射击射程内最多 2 名匪徒并塞入致伤子弹。",
            Self::MarshalArrest => "在同车厢逮捕一名匪徒押入囚车并没收其 $500 通缉令。",
            Self::MarshalRide => "警长策马追击：进入驿马车或沿列车移动 1–3 节。",
            Self::Bullet { .. } => "中弹负伤卡，无法在谋划阶段打出，仅会堵塞手牌。",
        }
    }

    /// 按所属角色返回对应牌面素材键。
    pub fn asset_id(self, owner: Character) -> String {
        match self {
            Self::Bullet { shooter: None, .. } => "act_neutral_bullet".to_string(),
            Self::Bullet {
                shooter: Some(ch), ..
            } => format!("act_{}_bullet", ch.code()),
            Self::Move => format!("act_{}_move", owner.code()),
            Self::Floor => format!("act_{}_floor", owner.code()),
            Self::Shoot => format!("act_{}_shoot", owner.code()),
            Self::Punch => format!("act_{}_punch", owner.code()),
            Self::Rob => format!("act_{}_rob", owner.code()),
            Self::MoveMarshal => format!("act_{}_marshal", owner.code()),
            Self::Ride => format!("act_{}_ride", owner.code()),
            Self::BrilliantIdea => format!("act_{}_idea", owner.code()),
            Self::MarshalMove => "act_marshal_move".to_string(),
            Self::MarshalSprint => "act_marshal_sprint".to_string(),
            Self::MarshalFloor => "act_marshal_floor".to_string(),
            Self::MarshalShoot => "act_marshal_shoot".to_string(),
            Self::MarshalArrest => "act_marshal_arrest".to_string(),
            Self::MarshalRide => "act_marshal_ride".to_string(),
        }
    }
}

/// 一张实体行动/中弹卡牌实例（`id` 严格保密，绝不进入公开状态）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub kind: ActionKind,
}

/// 回合牌中的单个出牌槽位规则。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnSlot {
    /// 普通明牌出牌。
    Normal,
    /// 隧道暗牌出牌（背面朝下）。
    Tunnel,
    /// 加速双动（每位玩家连续出两张牌）。
    SpeedingUp,
    /// 折返逆序（按逆时针顺序出牌）。
    Reverse,
}

impl TurnSlot {
    /// 槽位中文简称。
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "明牌",
            Self::Tunnel => "隧道暗牌",
            Self::SpeedingUp => "加速连动",
            Self::Reverse => "逆序折返",
        }
    }
}

/// 轮末触发的回合/终点站事件。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundEvent {
    /// 无轮末事件（隧道/断桥）。
    None,
    /// 愤怒的警长：警长射杀车头车顶所有匪徒，并向车尾移动 1 节。
    AngryMarshal,
    /// 旋转吊臂：所有在车顶的匪徒被扫至车尾车顶。
    SwivelArm,
    /// 紧急刹车：所有在车顶的匪徒向车头滑移 1 节。
    Braking,
    /// 全员大劫案：警长所在车厢额外掉落第二个保险箱（或 $500 宝石）。
    TakeItAll,
    /// 乘客反抗：所有在车厢内的匪徒各吃 1 张中立子弹。
    PassengersRebellion,
    /// 终点站·顺手牵羊：独自待在某车厢（内或顶）的匪徒各获 1 个 $250 钱袋。
    Pickpocketing,
    /// 终点站·警长复仇：车头车顶所有匪徒各自掉落身上最值钱的钱袋。
    MarshalsRevenge,
    /// 终点站·车长人质：留在车头（内或顶）的每位匪徒获得 $250 赎金。
    HostageOfConductor,
    /// 车马飞渡·马车急驰：驿马车向车尾移动 1 节，车顶匪徒若与守卫同处则中弹。
    StagecoachRush,
    /// 车马飞渡·威士忌狂欢：所有车厢内匪徒各补充 1 瓶普通威士忌（上限 2 瓶）。
    WhiskeyParty,
    /// 车马飞渡终点站·劫马大逃亡：身处驿马车（内或顶）的匪徒额外获 $300 赏金。
    StationStagecoach,
    /// 警匪风云·监狱暴动：所有囚车中的匪徒趁乱越狱至车尾车顶，警长向车尾移动 1 节。
    PrisonBreak,
    /// 警匪风云·警长怒火：与警长同车厢的匪徒立即各吃 1 张中立子弹。
    MarshalFury,
    /// 警匪风云终点站·押解入城：仍在囚车内的匪徒失去 1 件战利品，警长额外得分。
    StationPrison,
}

impl RoundEvent {
    /// 中文事件名称。
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "平稳行车",
            Self::AngryMarshal => "愤怒的警长",
            Self::SwivelArm => "旋转吊臂",
            Self::Braking => "紧急刹车",
            Self::TakeItAll => "天降财宝",
            Self::PassengersRebellion => "乘客反抗",
            Self::Pickpocketing => "终点站·顺手牵羊",
            Self::MarshalsRevenge => "终点站·警长复仇",
            Self::HostageOfConductor => "终点站·车长赎金",
            Self::StagecoachRush => "马车急驰",
            Self::WhiskeyParty => "威士忌补给",
            Self::StationStagecoach => "终点站·驿马突围",
            Self::PrisonBreak => "囚车暴动",
            Self::MarshalFury => "警长怒火",
            Self::StationPrison => "终点站·铁窗押解",
        }
    }
}

/// 一张回合牌或第 5 轮终点站牌。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundCard {
    pub id: String,
    pub name: String,
    pub asset_id: String,
    pub slots: Vec<TurnSlot>,
    pub event: RoundEvent,
    pub is_station: bool,
    pub detail: String,
}

/// 《车马飞渡》人质牌类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostageKind {
    /// 牧师：$900，每轮少抓 1 张手牌。
    Priest,
    /// 贵妇：$700，无法执行上下层以外的特定增益（每轮起始手牌不变，终局稳定 $700）。
    OldLady,
    /// 牌手：$250 + 每持有一个钱袋额外 +$150。
    PokerPlayer,
    /// 摄影师：$200，可令你洞悉车厢财宝，终局每个宝石额外 +$200。
    Photographer,
    /// 银行家：$1000，若同时持有保险箱额外 +$250。
    Banker,
    /// 女教师：$800，终局若未中弹额外 +$200。
    Teacher,
    /// 贵宾犬：$1000，绑架时立刻吃 1 张中立子弹。
    Poodle,
    /// 伯爵夫人：$500，终局在车头或驿马车额外 +$300。
    Countess,
}

impl HostageKind {
    /// 全部 8 张人质牌。
    pub const ALL: [Self; 8] = [
        Self::Priest,
        Self::OldLady,
        Self::PokerPlayer,
        Self::Photographer,
        Self::Banker,
        Self::Teacher,
        Self::Poodle,
        Self::Countess,
    ];

    /// 紧凑英文代号（与 `hostage_{code}` 素材键严格对齐）。
    pub const fn code(self) -> &'static str {
        match self {
            Self::Priest => "priest",
            Self::OldLady => "old_lady",
            Self::PokerPlayer => "poker",
            Self::Photographer => "photographer",
            Self::Banker => "banker",
            Self::Teacher => "teacher",
            Self::Poodle => "poodle",
            Self::Countess => "countess",
        }
    }

    /// 中文名称。
    pub const fn name(self) -> &'static str {
        match self {
            Self::Priest => "牧师人质",
            Self::OldLady => "老妇人质",
            Self::PokerPlayer => "赌徒人质",
            Self::Photographer => "摄影师人质",
            Self::Banker => "银行家人质",
            Self::Teacher => "女教师人质",
            Self::Poodle => "贵宾犬人质",
            Self::Countess => "伯爵夫人人质",
        }
    }

    /// 基础赎金价值。
    pub const fn base_value(self) -> u32 {
        match self {
            Self::Priest => 900,
            Self::OldLady => 700,
            Self::PokerPlayer => 250,
            Self::Photographer => 200,
            Self::Banker => 1000,
            Self::Teacher => 800,
            Self::Poodle => 1000,
            Self::Countess => 500,
        }
    }

    /// 素材键名。
    pub const fn asset_id(self) -> &'static str {
        match self {
            Self::Priest => "hostage_priest",
            Self::OldLady => "hostage_old_lady",
            Self::PokerPlayer => "hostage_poker",
            Self::Photographer => "hostage_photographer",
            Self::Banker => "hostage_banker",
            Self::Teacher => "hostage_teacher",
            Self::Poodle => "hostage_poodle",
            Self::Countess => "hostage_countess",
        }
    }

    /// 效果短述。
    pub const fn detail(self) -> &'static str {
        match self {
            Self::Priest => "终局 $900，持有期间每轮起手少抓 1 张牌。",
            Self::OldLady => "终局稳拿 $700 赎金。",
            Self::PokerPlayer => "终局 $250，且你每持有一个钱袋额外 +$150。",
            Self::Photographer => "终局 $200，且你每持有一颗宝石额外 +$200。",
            Self::Banker => "终局 $1000，若同时持有保险箱额外 +$250。",
            Self::Teacher => "终局 $800，若整局未中弹额外 +$200。",
            Self::Poodle => "终局 $1000，绑架时立刻吃 1 张中立子弹。",
            Self::Countess => "终局 $500，终局位于车头或驿马车额外 +$300。",
        }
    }
}

/// 战利品种类（钱袋隐藏面额，其余公开价值）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LootKind {
    /// 钱袋（面额 250/300/350/400/450/500，对他人保密至终局）。
    Purse(u32),
    /// 红宝石（明面 $500）。
    Jewel,
    /// 保险箱（明面 $1000）。
    Strongbox,
    /// 邮袋（警匪风云，明面 $250/$500）。
    MailBag(u32),
    /// 普通威士忌（喝掉立即补抽 2 张手牌）。
    WhiskeyNormal,
    /// 陈年威士忌（喝掉本轮可多出 1 张行动牌）。
    WhiskeyOld,
}

impl LootKind {
    /// 公开类型代号（不含钱袋私密面额）。
    pub const fn public_code(self) -> &'static str {
        match self {
            Self::Purse(_) => "purse",
            Self::Jewel => "jewel",
            Self::Strongbox => "strongbox",
            Self::MailBag(_) => "mailbag",
            Self::WhiskeyNormal => "whiskey_normal",
            Self::WhiskeyOld => "whiskey_old",
        }
    }

    /// 公开名称（不含钱袋私密面额）。
    pub const fn public_label(self) -> &'static str {
        match self {
            Self::Purse(_) => "钱袋",
            Self::Jewel => "宝石($500)",
            Self::Strongbox => "保险箱($1000)",
            Self::MailBag(v) => {
                if v >= 500 {
                    "大邮袋($500)"
                } else {
                    "邮袋($250)"
                }
            }
            Self::WhiskeyNormal => "普通威士忌",
            Self::WhiskeyOld => "陈年威士忌",
        }
    }

    /// 实际计分价值（威士忌不计分）。
    pub const fn score_value(self) -> u32 {
        match self {
            Self::Purse(v) | Self::MailBag(v) => v,
            Self::Jewel => 500,
            Self::Strongbox => 1000,
            Self::WhiskeyNormal | Self::WhiskeyOld => 0,
        }
    }

    /// 公开可知的价值（钱袋为 0，终局才揭示）。
    pub const fn public_value(self) -> u32 {
        match self {
            Self::Purse(_) | Self::WhiskeyNormal | Self::WhiskeyOld => 0,
            Self::Jewel => 500,
            Self::Strongbox => 1000,
            Self::MailBag(v) => v,
        }
    }

    /// 素材键名。
    pub const fn asset_id(self) -> &'static str {
        match self {
            Self::Purse(_) => "loot_purse",
            Self::Jewel => "loot_jewel",
            Self::Strongbox => "loot_strongbox",
            Self::MailBag(_) => "loot_mailbag",
            Self::WhiskeyNormal | Self::WhiskeyOld => "card_whiskey",
        }
    }
}

/// 警长个人目标（《警匪风云》，开局抽取 5 项，达成至少 4 项即直接获胜）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarshalGoalKind {
    /// 逮捕指定匪徒（夺取其通缉令）。
    CaptureBandit(Character),
    /// 终局至少保住 1 个保险箱未被匪徒拿走。
    ProtectStrongbox,
    /// 终局至少保住 1 个邮袋留在列车上。
    ProtectMailBag,
    /// 整局累计射出至少 4 发子弹。
    FireFourShots,
    /// 整局累计逮捕至少 2 名匪徒。
    ArrestTwoBandits,
    /// 整局从未被匪徒拳击命中。
    NeverPunched,
    /// 整局被匪徒射击不超过 1 次。
    AtMostOneShot,
}

impl MarshalGoalKind {
    /// 目标稳定代号（供 AI 私有投影与静态规则对照）。
    pub const fn code(self) -> &'static str {
        match self {
            Self::CaptureBandit(_) => "capture_bandit",
            Self::ProtectStrongbox => "protect_strongbox",
            Self::ProtectMailBag => "protect_mailbag",
            Self::FireFourShots => "fire_four_shots",
            Self::ArrestTwoBandits => "arrest_two_bandits",
            Self::NeverPunched => "never_punched",
            Self::AtMostOneShot => "at_most_one_shot",
        }
    }

    /// 逮捕目标对应的匪徒角色（仅 `CaptureBandit` 存在）。
    pub const fn target_character(self) -> Option<Character> {
        match self {
            Self::CaptureBandit(ch) => Some(ch),
            _ => None,
        }
    }

    /// 目标中文描述（仅警长与特权视角可见）。
    pub fn description(self) -> String {
        match self {
            Self::CaptureBandit(ch) => format!("逮捕 {} 并收缴通缉令", ch.name()),
            Self::ProtectStrongbox => "终局至少保住 1 个保险箱留在车上".into(),
            Self::ProtectMailBag => "终局至少保住 1 个邮袋留在车上".into(),
            Self::FireFourShots => "整局累计射击至少 4 发子弹".into(),
            Self::ArrestTwoBandits => "整局累计逮捕至少 2 次匪徒".into(),
            Self::NeverPunched => "整局从未被匪徒拳击命中".into(),
            Self::AtMostOneShot => "整局被匪徒射击不超过 1 次".into(),
        }
    }
}

/// 使用确定性 RNG 执行 Fisher-Yates 洗牌。
pub fn shuffle<T>(items: &mut [T], rng: &mut impl PluginRng) {
    if items.len() <= 1 {
        return;
    }
    for i in (1..items.len()).rev() {
        let j = (rng.next_u64() as usize) % (i + 1);
        items.swap(i, j);
    }
}

/// 为匪徒构造初始行动牌库（原版 10 张，车马飞渡 +1 骑乘，警匪风云 +1 奇思妙想）。
pub fn build_bandit_deck(mode: GameMode, next_id: &mut u32) -> Vec<Card> {
    let mut kinds = vec![
        ActionKind::Move,
        ActionKind::Move,
        ActionKind::Floor,
        ActionKind::Floor,
        ActionKind::Shoot,
        ActionKind::Shoot,
        ActionKind::Punch,
        ActionKind::Rob,
        ActionKind::Rob,
    ];
    // 基础与车马模式含「调动 NPC 警长」牌；警匪风云由玩家扮演警长，改为奇思妙想牌
    if !mode.has_marshal_exp() {
        kinds.push(ActionKind::MoveMarshal);
    } else {
        kinds.push(ActionKind::BrilliantIdea);
    }
    if mode.has_stagecoach() {
        kinds.push(ActionKind::Ride);
    }
    kinds
        .into_iter()
        .map(|kind| {
            *next_id += 1;
            Card {
                id: format!("c{:03}", *next_id),
                kind,
            }
        })
        .collect()
}

/// 为玩家扮演的山姆警长构造专属行动牌库（10 张）。
pub fn build_marshal_deck(mode: GameMode, next_id: &mut u32) -> Vec<Card> {
    let mut kinds = vec![
        ActionKind::MarshalMove,
        ActionKind::MarshalMove,
        ActionKind::MarshalSprint,
        ActionKind::MarshalFloor,
        ActionKind::MarshalFloor,
        ActionKind::MarshalShoot,
        ActionKind::MarshalShoot,
        ActionKind::MarshalArrest,
        ActionKind::MarshalArrest,
    ];
    if mode.has_stagecoach() {
        kinds.push(ActionKind::MarshalRide);
    } else {
        kinds.push(ActionKind::MarshalSprint);
    }
    kinds
        .into_iter()
        .map(|kind| {
            *next_id += 1;
            Card {
                id: format!("c{:03}", *next_id),
                kind,
            }
        })
        .collect()
}

/// 构筑本局 5 张回合牌（4 张常规回合牌 + 第 5 轮终点站牌）。
///
/// 2–4 人槽位按卡面图标逐格读取：空框为明牌，马蹄为隧道暗牌，双联框为加速连动，折返箭头为逆序。
/// 5 人及以上沿用较短的另一套节奏；目前入库的回合牌图都是 2–4 人这一面。
pub fn build_round_deck(mode: GameMode, player_count: usize, rng: &mut impl PluginRng) -> Vec<RoundCard> {
    let large = player_count >= 5;
    let mut normals = vec![
        RoundCard {
            id: "r_angry".into(),
            name: "愤怒的警长".into(),
            asset_id: "round_angry_marshal".into(),
            slots: if large {
                vec![TurnSlot::Normal, TurnSlot::Normal, TurnSlot::Reverse]
            } else {
                vec![
                    TurnSlot::Normal,
                    TurnSlot::Tunnel,
                    TurnSlot::SpeedingUp,
                    TurnSlot::Normal,
                ]
            },
            event: RoundEvent::AngryMarshal,
            is_station: false,
            detail: "轮末警长向车头车顶开火并向车尾移动 1 节。".into(),
        },
        RoundCard {
            id: "r_tunnels".into(),
            name: "双隧道穿越".into(),
            asset_id: "round_tunnels".into(),
            slots: if large {
                vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Tunnel]
            } else {
                vec![
                    TurnSlot::Normal,
                    TurnSlot::Tunnel,
                    TurnSlot::Normal,
                    TurnSlot::Tunnel,
                    TurnSlot::Normal,
                ]
            },
            event: RoundEvent::None,
            is_station: false,
            detail: "连续驶入山体隧道，多个回合背面暗置出牌，无轮末事件。".into(),
        },
        RoundCard {
            id: "r_swivel".into(),
            name: "旋转吊臂".into(),
            asset_id: "round_swivel_arm".into(),
            slots: if large {
                vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Normal]
            } else {
                vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Normal, TurnSlot::Normal]
            },
            event: RoundEvent::SwivelArm,
            is_station: false,
            detail: "轮末铁轨吊臂横扫，车顶所有匪徒被扫至车尾车顶。".into(),
        },
        RoundCard {
            id: "r_bridge".into(),
            name: "峡谷高桥".into(),
            asset_id: "round_bridge".into(),
            slots: if large {
                vec![TurnSlot::Normal, TurnSlot::Normal]
            } else {
                vec![TurnSlot::Normal, TurnSlot::SpeedingUp, TurnSlot::Normal]
            },
            event: RoundEvent::None,
            is_station: false,
            detail: "疾驰通过高桥，节奏紧凑（2–4 人局含加速连出两张），无轮末事件。".into(),
        },
        RoundCard {
            id: "r_braking".into(),
            name: "紧急刹车".into(),
            asset_id: "round_braking".into(),
            slots: if large {
                vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Normal]
            } else {
                vec![TurnSlot::Normal, TurnSlot::Normal, TurnSlot::Normal, TurnSlot::Normal]
            },
            event: RoundEvent::Braking,
            is_station: false,
            detail: "轮末列车急刹，车顶所有匪徒惯性向车头前滑 1 节。".into(),
        },
        RoundCard {
            id: "r_take_all".into(),
            name: "天降财宝".into(),
            asset_id: "round_take_it_all".into(),
            slots: if large {
                vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Reverse]
            } else {
                vec![
                    TurnSlot::Normal,
                    TurnSlot::Normal,
                    TurnSlot::Tunnel,
                    TurnSlot::Normal,
                    TurnSlot::Normal,
                ]
            },
            event: RoundEvent::TakeItAll,
            is_station: false,
            detail: "轮末警长所在车厢额外掉落一颗 $500 宝石。".into(),
        },
        RoundCard {
            id: "r_rebellion".into(),
            name: "乘客反抗".into(),
            asset_id: "round_rebellion".into(),
            slots: if large {
                vec![TurnSlot::Normal, TurnSlot::Normal, TurnSlot::Reverse]
            } else {
                vec![TurnSlot::Normal, TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Reverse]
            },
            event: RoundEvent::PassengersRebellion,
            is_station: false,
            detail: "轮末车厢内所有匪徒遭乘客反击，各吃 1 张中立子弹。".into(),
        },
    ];

    if mode.has_stagecoach() {
        normals.push(RoundCard {
            id: "r_stagecoach_rush".into(),
            name: "马车急驰".into(),
            asset_id: "round_stagecoach_rush".into(),
            slots: if large {
                vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Normal]
            } else {
                vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Normal]
            },
            event: RoundEvent::StagecoachRush,
            is_station: false,
            detail: "轮末驿马车向车尾移动 1 节，霰弹枪守卫压制同车顶匪徒。".into(),
        });
        normals.push(RoundCard {
            id: "r_whiskey_party".into(),
            name: "威士忌补给".into(),
            asset_id: "round_whiskey_party".into(),
            slots: if large {
                vec![TurnSlot::Normal, TurnSlot::Normal, TurnSlot::Reverse]
            } else {
                vec![
                    TurnSlot::Normal,
                    TurnSlot::Normal,
                    TurnSlot::Normal,
                    TurnSlot::Tunnel,
                    TurnSlot::Normal,
                ]
            },
            event: RoundEvent::WhiskeyParty,
            is_station: false,
            detail: "轮末车厢内匪徒各补充 1 瓶普通威士忌。".into(),
        });
    }

    if mode.has_marshal_exp() {
        normals.push(RoundCard {
            id: "r_prison_break".into(),
            name: "囚车暴动".into(),
            asset_id: "round_prison_break".into(),
            slots: if large {
                vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Reverse]
            } else {
                vec![
                    TurnSlot::Normal,
                    TurnSlot::Normal,
                    TurnSlot::Tunnel,
                    TurnSlot::Tunnel,
                    TurnSlot::Normal,
                ]
            },
            event: RoundEvent::PrisonBreak,
            is_station: false,
            detail: "轮末囚车内匪徒趁乱越狱至车尾车顶！".into(),
        });
        normals.push(RoundCard {
            id: "r_marshal_fury".into(),
            name: "警长怒火".into(),
            asset_id: "round_marshal_fury".into(),
            slots: if large {
                vec![TurnSlot::Normal, TurnSlot::Normal, TurnSlot::Tunnel]
            } else {
                vec![TurnSlot::Normal, TurnSlot::Normal, TurnSlot::Normal]
            },
            event: RoundEvent::MarshalFury,
            is_station: false,
            detail: "轮末与警长同车厢的匪徒各吃 1 张中立子弹。".into(),
        });
    }

    let mut stations = vec![
        RoundCard {
            id: "s_pickpocket".into(),
            name: "终点站·顺手牵羊".into(),
            asset_id: "station_pickpocketing".into(),
            slots: vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Normal],
            event: RoundEvent::Pickpocketing,
            is_station: true,
            detail: "终局前独自留在车厢或车顶的匪徒各得 1 个 $250 钱袋。".into(),
        },
        RoundCard {
            id: "s_revenge".into(),
            name: "终点站·警长复仇".into(),
            asset_id: "station_revenge".into(),
            slots: vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Normal],
            event: RoundEvent::MarshalsRevenge,
            is_station: true,
            detail: "终局前车头车顶的匪徒各自丢失 1 个最值钱的钱袋。".into(),
        },
        RoundCard {
            id: "s_hostage".into(),
            name: "终点站·车长赎金".into(),
            asset_id: "station_hostage".into(),
            slots: vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Normal],
            event: RoundEvent::HostageOfConductor,
            is_station: true,
            detail: "终局前留在车头（内或顶）的每位匪徒获得 $250 赎金。".into(),
        },
    ];
    if mode.has_stagecoach() {
        stations.push(RoundCard {
            id: "s_stagecoach".into(),
            name: "终点站·驿马突围".into(),
            asset_id: "station_stagecoach".into(),
            slots: vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Normal],
            event: RoundEvent::StationStagecoach,
            is_station: true,
            detail: "终局前留在驿马车上的每位匪徒获得 $300 突围赏金。".into(),
        });
    }
    if mode.has_marshal_exp() {
        stations.push(RoundCard {
            id: "s_prison".into(),
            name: "终点站·铁窗押解".into(),
            asset_id: "station_prison".into(),
            slots: vec![TurnSlot::Normal, TurnSlot::Tunnel, TurnSlot::Normal],
            event: RoundEvent::StationPrison,
            is_station: true,
            detail: "终局前仍在囚车中的匪徒失去 1 件战利品。".into(),
        });
    }

    shuffle(&mut normals, rng);
    shuffle(&mut stations, rng);
    let mut deck: Vec<RoundCard> = normals.into_iter().take(4).collect();
    deck.push(stations.remove(0));
    deck
}
