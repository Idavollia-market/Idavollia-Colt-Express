# 柯尔特快车

2 至 7 人西部列车大劫案！还原原版与《车马飞渡》《警匪风云》双扩展：五轮明暗谋划、火车与驿马车穿梭枪战、警长追捕与囚车越狱。

![游戏封面](assets/cover.webp)

## 安装与联机

1. 从 [Releases](https://github.com/Idavollia-market/Idavollia-Colt-Express/releases/latest) 下载以 colt_express 开头的 .atp 附件。
2. 在支持引擎 API 2.0 的 Idavollia 客户端中打开「设置 → 插件」，导入文件并启用《柯尔特快车》。
3. 从游戏库创建 2 至 7 人房间。联机时，房主与客机均需安装同一版本，并使用支持沙盒面板的客户端。

## 从源码构建

安装 Rust 1.100.1 或更高版本和 atp 0.2.0。在仓库根目录运行以下 PowerShell 命令。

~~~powershell
rustup target add wasm32-unknown-unknown
cargo test --locked
cargo build --locked --target wasm32-unknown-unknown --release --target-dir target
Copy-Item -LiteralPath target/wasm32-unknown-unknown/release/atp_colt_express.wasm -Destination plugin.wasm -Force
atp validate .
atp sim . --players 2 --games 10 --seed 1
atp sim . --players 7 --games 10 --seed 1
atp pack . -o dist
atp validate dist/colt_express-0.2.4.atp
~~~

## 许可范围

本插件的原创代码按 [MIT 许可证](LICENSE) 开源。游戏名称、商标、美术素材和第三方组件的权利归各自权利人所有。随附的 SDK（.cargo/atp-sdk）及其他第三方代码保留各自的许可声明，不适用本仓库的 MIT 授权。
