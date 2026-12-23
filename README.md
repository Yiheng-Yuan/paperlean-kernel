# Paper-Lean Kernel 2.1.0

[Paper-Lean](https://paperlean.top/) · Rust / WebAssembly · [中文说明](#中文说明)

## Public source for review

This repository contains the finite verification kernel used by Paper-Lean 2.1. It checks bounded integer programs and enumerates ordered signed networks consistent with a set of discrete observations. Native and WebAssembly builds share the same Rust implementation. The browser interface, document parsing pipeline, research projects and Lean toolchain are outside this repository.

**License status** — Paper-Lean's original code is published for inspection. No open-source license is granted. Third-party components retain their own licenses. See [RUST-NOTICES.txt](RUST-NOTICES.txt).

Reviewers can compare the input examples and expected results under [examples](examples), inspect [the regression tests](tests), and run the commands below. The release build uses Rust 1.90.0 with the locked dependencies. The WebAssembly module embedded in the 2.1.0 web build has SHA-256 digest `9eb72af8ce5d094a24d3af164d49950643ff790a72985f346021a228d9b8a4ab`. Build settings and toolchain versions can affect binary reproducibility.

An exact result is conditional on the encoded assumptions, data and model class. A unique survivor does not establish a unique real-world mechanism. Use synthetic inputs in public reports. Never submit unpublished research, personal data or credentials.

## 中文说明

本仓库公开 Paper-Lean 2.1 的 Rust 验证内核，供检查计算规则、测试样例和结论边界。**原创代码暂未授予开源许可。** 第三方组件保留各自的许可声明，详见 [RUST-NOTICES.txt](RUST-NOTICES.txt)。反馈问题时请使用合成示例，避免公开未发表研究、个人数据或凭据。

内核用 Rust 实现整数程序的有界核查和有限机制辨识。命令行与 WebAssembly 共用同一检查入口。包内没有网页、用户项目、实际研究记录、密钥或编译产物。两个样例都是为复算而构造的匿名整数例题。内核可以离线运行，不负责加载论文、访问远程服务、执行用户代码或签发验收凭证。

## 本地构建

从解压后的源码根目录运行。Cargo.toml 声明 Rust 1.85 起，实际复核环境是 Rust 1.90.0、Cargo 1.90.0 和 macOS arm64，未测试最低声明版本。首次构建需有 Cargo.lock 中锁定的依赖包缓存或取得这些依赖。缓存齐备时可在对应 Cargo 命令中追加 --offline。Wasm 构建另需预装 wasm32-unknown-unknown 标准库。复算程序只使用 Python 3.10 及以上版本的标准库。

~~~sh
cargo test --locked
cargo build --release --locked
RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo" cargo build --lib --release --locked --target wasm32-unknown-unknown
python3 -IB verify.py
python3 -IB verify.py --bin target/release/paperlean-kernel
~~~

如自行设置 CARGO_TARGET_DIR，请相应调整可执行文件路径。运行 verify.py 时不传 --bin 即可独立重算两项固定例题的关键结论。指定可信二进制后还会逐字段核对完整输出，并检查潜变量泄漏、观测更改、重复字段和超长请求四项负对照。校验脚本只覆盖这些样例，没有验证任意输入上的程序正确性。

## 使用方法

~~~sh
target/release/paperlean-kernel program < examples/program.json
target/release/paperlean-kernel identify < examples/identify.json
~~~

每次调用从标准输入接收一份 UTF-8 JSON，最大 32 KiB。禁止重复键、浮点和指数记数法。退出码 0 表示完成了检查，2 表示拒绝输入，1 用于参数或输入读取错误。请同时查看 ok 和 data。找到反例、多个机制相容和所有机制被排除都可以是一次成功计算的结果。

### program

变量有可观测 input 和仅供评价的 latent 两类。程序只能读取可观测量。声明有限闭区间后，内核枚举全部元组，按 assume 保留合法元组，再对每个目标分别检查。允许绝对值、加减、取最小或最大值以及正整数常量除法。除法向下取整，例如 −1 除以 2 得 −1。最多 6 个变量和 100 万个元组，每棵表达式树限 127 个节点、16 层。空适用集被拒绝。一次输入违反多个目标只在总失败数中计算一次。

例题让 X 取 −3 到 3，真值 T 取 −1 到 1，前提为两者之差的绝对值至多为 1。目标是比较 X 除以 2 向下取整后的结果与真值。21 个元组中有 9 个满足前提。4 个不能精确命中，9 个全部满足误差不超过 1。期望完整输出见 examples/program.expected.json。

### identify

指定顺序固定的 2 至 5 个节点。只允许从前向后连边，每条边权可取 −1、0、1，共享时滞取允许集合中的 1 或 2。内部时间为负时所有状态为零。之后固定的坐标持续取指定值，其他坐标取上游在一个时滞前的加权和，并截断到 [−1,1]。time = 0 表示稳态，正时间表示指定时刻。固定坐标在返回结果中以 null 掩去。

例题有 3 个可能边位、2 个时滞，故穷举 54 个模型。单个公开条件留下 3 张图和 6 个模型。最佳候选实验能将这 6 个模型分成 3 类，最坏仍剩 3 个，可区分 15 对中的 11 对。另行留出的条件只有 2 个相容模型。留出数据不参与训练候选筛选。若用这条留出记录继续改进提案，须另外准备新的未使用条件验证。

核查输出依次区分逻辑相容、程序语义交叉检查、数据一致性、前提、可辨识性、外部有效性、可证伪性。状态 unique 只表示在选定候选族中有唯一解，ambiguous 表示至少两个候选，incompatible 表示该族全部被排除。现实中的前提和数据来源仍需校准、独立证据与实验核实。

## 审核重点

- src/lib.rs 对照两种入口检查解码、重复键、整数限制和摘要。policyHash 包含 schema、nodes、lags、designs、assumptions。dataHash 包含 observations 和 holdout。来源标签和真实测量过程未由这些摘要认证。
- src/program.rs 检查变量作用域、取整语义、溢出路径、空前提和元组总量。有限枚举找不到反例并不能推出所有整数上成立。
- src/mechanism.rs 检查枚举顺序、掩码、时间别名、前向模型、递归比对与实验排序。该函数只对显示的机制见证和相应条件做双重语义核验。setHash 按接收节点再按发送节点排列边位，权重加 1 后写单字节，各行末追加时滞字节。排序先最小化最大残余组，再最大化分离模型对数，最后按标识符处理平局。这个准则没有纳入实验成本、测量噪声或未知模型族。
- src/wasm.rs 使用每次独立实例和按小端传送的 4 字节字组。append 用于输入，process 的参数 1、2 分别对应 program、identify，read4 按字节偏移读取输出。宿主必须检查长度和返回状态。导出符号属性、宿主、工具链及第三方依赖都需要单独审阅。
- 数学命题的无界证明由外部 Lean 工具链处理。本仓库不包含 Lean 内核，没有对 Rust 编译器、Wasm 虚拟机、所有翻译步骤或真实世界的科学主张给出形式化证明。

RUST-NOTICES.txt 记录 Cargo.lock 中全部 21 个注册库依赖的版本、来源、归档摘要与许可文本，包含构建期和目标特有依赖。文件清单 files.sha256 便于核对归档内容，自身不列入摘要。它不能替代可信发布签名或项目许可证。
