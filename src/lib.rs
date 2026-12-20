//! 柯尔特快车（含车马飞渡与警匪风云双扩展）WASM 规则入口
//!
//! 职责：
//!   1. 接入无 WASI 的 WASM 插件 ABI，管理 2 至 7 人西部列车大劫案完整状态流转。
//!   2. 严格清洗开局席位、保持同种子确定性，并保证各视角物理零泄密。

#![cfg_attr(not(test), no_std)]

extern crate alloc;
// 使用目标工具链的分配器与 panic 运行时，规则逻辑仅依赖 core 与 alloc。
#[cfg(not(test))]
extern crate std;

mod actions;
mod cards;
mod presentation;
mod state;
mod view;

#[cfg(test)]
mod tests;

use alloc::{collections::BTreeMap, string::ToString, vec, vec::Vec};
use plugin_sdk::{AtpPlugin, PluginRng, abi::*, export_plugin};
use serde_json::{Value, json};

use state::Board;

/// 无状态规则裁决器。
#[derive(Default)]
pub struct ColtExpress;

impl AtpPlugin for ColtExpress {
    fn init_game(
        &self,
        mut input: InitGameInput,
        rng: &mut impl PluginRng,
    ) -> Result<InitGameOutput, AbiError> {
        if input.players.iter().any(|p| p.seat_no == 0) {
            return Err(AbiError::new("invalid_players", "座号必须从 1 开始"));
        }
        if input
            .players
            .iter()
            .any(|p| p.player_type == PlayerType::Npc)
        {
            return Err(AbiError::new("invalid_players", "本游戏不支持 NPC 席位"));
        }
        // 冒烟校验可能传入 GM 席位，无主持人桌游必须先过滤掉。
        input.players.retain(|p| p.player_type != PlayerType::Gm);
        input.players.sort_unstable_by_key(|p| p.seat_no);

        let ids: BTreeMap<_, _> = input.players.iter().map(|p| (&p.id, ())).collect();
        if !(2..=7).contains(&input.players.len())
            || ids.len() != input.players.len()
            || input
                .players
                .iter()
                .any(|p| p.id.trim().is_empty() || p.display_name.trim().is_empty())
            || input
                .players
                .windows(2)
                .any(|w| w[0].seat_no == w[1].seat_no)
        {
            return Err(AbiError::new(
                "invalid_players",
                "参战席位人数（2–7）、标识、昵称或座次无效",
            ));
        }

        let seats: Vec<PlayerSeatView> = input
            .players
            .into_iter()
            .map(|p| PlayerSeatView {
                actor_id: p.id,
                seat_no: p.seat_no,
                display_name: p.display_name,
            })
            .collect();

        let identities: BTreeMap<_, _> = seats
            .iter()
            .map(|s| {
                (
                    s.actor_id.clone(),
                    PlayerIdentity {
                        role_id: Some("outlaw".into()),
                        team_id: None,
                    },
                )
            })
            .collect();

        let mode = input.config.get("mode").map_or(Some("base"), Value::as_str)
            .and_then(cards::GameMode::from_code)
            .ok_or_else(|| AbiError::new("invalid_config", "未知的列车玩法"))?;
        let mut events = vec![NewEvent {
            event_type: "game_created".into(),
            actor_id: None,
            payload: json!({"mode": mode.code()}),
            visibility: VisibilityScope::Public,
        }];
        let board = Board::new(input.room_id, seats, mode, rng, &mut events);
        let phase = board.phase();
        let data = serde_json::to_value(&board)
            .map_err(|e| AbiError::new("state_encode", e.to_string()))?;

        Ok(InitGameOutput {
            state: PluginState {
                phase,
                data,
                identities,
            },
            events,
        })
    }

    fn project_view(&self, input: ProjectViewInput) -> Result<ProjectedView, AbiError> {
        let board = decode_board(input.state.data)?;
        Ok(board.project(input.viewer))
    }

    fn project_presentation(
        &self,
        input: ProjectPresentationInput,
    ) -> Result<Option<Presentation>, AbiError> {
        let board = decode_board(input.state.data)?;
        Ok(board.presentation(&input.viewer, &input.step_events))
    }

    fn validate_action(&self, input: ValidateActionInput) -> Result<ValidationResult, AbiError> {
        let board = decode_board(input.state)?;
        Ok(board.validate(&input.actor_id, &input.action))
    }

    fn apply_action(
        &self,
        input: ApplyActionInput,
        rng: &mut impl PluginRng,
    ) -> Result<ApplyActionOutput, AbiError> {
        let mut state = input.state;
        let mut board = decode_board(state.data)?;
        let (events, reenter_phase) = board.apply(&input.actor_id, &input.action, rng)?;
        state.phase = board.phase();
        state.data = serde_json::to_value(&board)
            .map_err(|e| AbiError::new("state_encode", e.to_string()))?;
        Ok(ApplyActionOutput {
            state,
            events,
            reenter_phase,
        })
    }

    fn check_victory(&self, input: CheckVictoryInput) -> Result<Option<VictoryResult>, AbiError> {
        let board = decode_board(input.state)?;
        Ok(board.outcome)
    }

    fn get_fallback_action(
        &self,
        input: FallbackActionInput,
    ) -> Result<Option<GameAction>, AbiError> {
        let board = decode_board(input.state.data)?;
        Ok(board.fallback(&input.actor_id))
    }
}

fn decode_board(state: Value) -> Result<Board, AbiError> {
    serde_json::from_value(state).map_err(|e| AbiError::new("invalid_state", e.to_string()))
}

export_plugin!(ColtExpress);
