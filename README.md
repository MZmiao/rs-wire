<h1 align="center">rs-wire</h1>

<p align="center">用 Rust 编写的 Go 依赖注入代码生成器，支持常用的 Google Wire 声明。</p>

<p align="center">
  <a href="#安装">安装</a> · <a href="#使用">使用</a> · <a href="#性能基准">性能基准</a> · <a href="#兼容范围">兼容范围</a> · <a href="#验证">验证</a>
</p>

## 安装

运行时需要 Go SDK。确保 `go` 和 `gofmt` 在 `PATH` 中。

### 通过 Go 安装

使用 Go 1.22 或更新版本安装[正式版本](https://github.com/MZmiao/rs-wire/releases)的启动器：

~~~sh
go install github.com/MZmiao/rs-wire/cmd/rs-wire@latest
rs-wire --version
rs-wire --help
~~~

将 `go env GOBIN` 指向的目录加入 `PATH`。如果该值为空，使用 `$(go env GOPATH)/bin`。固定版本时将 `@latest` 换成已发布的标签，例如 `@v0.1.2`。

`--version` 离线显示启动器对应的版本。首次运行 `--help` 或生成代码时，启动器从 GitHub Releases 下载同版本的原生程序，按 `SHA256SUMS` 校验后存入系统用户缓存目录下的 `rs-wire/<版本>/`。再次运行直接使用缓存。生成代码时，Go 仍需能解析项目依赖。

| 系统 | 预构建目标 |
| --- | --- |
| Linux（GNU） | amd64、arm64 |
| macOS | Intel、Apple Silicon |
| Windows | amd64 |

### 通过 Cargo 安装

使用 Rust stable、Cargo 和 C 编译器直接构建原生程序。选择此方式时无需 Go 启动器。

~~~sh
cargo install --locked --git https://github.com/MZmiao/rs-wire.git rs-wire
rs-wire --version
~~~

## 使用

在已有 [Google Wire](https://github.com/google/wire) 声明的 Go 项目中运行。保留项目对 `github.com/google/wire` 的依赖，生成时无需安装 `wire` 命令。

> [!IMPORTANT]
> 生成成功后，rs-wire 会覆盖目标包的 `wire_gen.go`。首次试用前先保存现有文件，生成后检查差异并运行包测试。

~~~sh
# 在包含注入器的目录中
rs-wire
go test .

# 或从模块根目录指定单个包
rs-wire ./cmd/server
go test ./cmd/server
~~~

[同包示例](tests/shared/wire.go) · [跨包注入](tests/cross/wire.go) · [接口绑定](tests/bind/wire.go) · [复合类型](tests/composite/wire.go) · [结构体注入](tests/struct/wire.go)

### 生成文件风格

从 `v0.1.2` 起，以 Google Wire v0.7.0 的输出为对照。生成文件沿用原版文件头、构建标签、导入分组、注入器注释和 `//go:generate` 指令。运行 `go generate` 仍会调用 Google Wire；要使用 Rust 生成器，请直接执行 `rs-wire`。

生成器还会保留匿名导入，复制注入文件里的普通函数、方法、类型、常量和变量。没有注入器时，命令成功退出并保留原文件。需要自定义文件头时运行 `rs-wire -header_file ./header.txt ./cmd/server`。

`v0.1.2` 通过了 [Google Wire v0.7.0 官方测试集](https://github.com/google/wire/tree/v0.7.0/internal/wire/testdata) 的 70 个案例。42 个正例的生成文件逐字节一致，另一个正例无需生成文件。43 个正例的运行输出一致，27 个反例均返回错误并保留已有文件。错误文案不要求逐字一致。

## 性能基准

在一个含 **3 个注入入口、30 次构造函数调用** 的 Go 包中，rs-wire 的生成耗时中位数为 **370 毫秒**，Google Wire 在同一任务上耗时约为其 **7.68 倍**。进程树的峰值 RSS 中位数降低 **95.7%**。

| 指标 | Google Wire v0.7.0 | rs-wire 0.1.0 | 降幅 |
| --- | ---: | ---: | ---: |
| 生成耗时 | 2.840 秒 | 0.370 秒 | 87.0% |
| 峰值 RSS | 1,112.92 MiB | 47.56 MiB | 95.7% |
| CPU 时间 | 5.097 秒 | 0.446 秒 | 91.3% |

[七轮逐次测量数据](docs/benchmark.csv) · 表中数值为中位数，降幅按未舍入数据计算。

### 测量方法

- **环境**：Apple M1 Pro，8 核，16 GiB，macOS arm64，Go 1.24.6，Rust 1.101.0。rs-wire 使用 Release 构建。两边均设置 `GOMAXPROCS=2` 和 `GOMEMLIMIT=2560MiB`。
- **流程**：保留 Go 和系统缓存，预热后交替串行运行，每款工具各 7 次。每次先移除副本中的生成文件，再启动新进程。计时包含包加载、生成和写盘，排除编译工具及测试的时间。
- **波动**：Google Wire 耗时 2.640 至 2.943 秒，rs-wire 耗时 0.357 至 0.385 秒。约每 5 毫秒采样一次进程组 RSS，包含 `go list` 等子进程。采样可能错过短时峰值，共享页可能重复计数。
- **校验**：两份生成代码均通过该包的测试。每轮核对构造函数名称和调用顺序，并检查同一工具的输出是否稳定。样本源码未公开，仓库内的示例用于功能验证。

### 性能提示

rs-wire 通过 `go list -deps -tags=wireinject` 获取包元数据，再用 tree-sitter-go 解析入口包和依赖注入涉及的源码。本次采样中，rs-wire 的进程树内存峰值出现在 `go list` 运行期间。

> [!NOTE]
> 以上结果来自单个包的预热测试。项目规模、依赖图和 Go 缓存状态都会影响结果。rs-wire 只检查部分 Go 类型规则，两款工具的检查范围有差异。评估自己的项目时，请使用 Release 构建，并先确认两份生成代码都通过测试。

## 兼容范围

支持同包普通函数、跨包导出函数、命名类型、指针、Map、切片和定长数组、注入器参数、嵌套 `wire.NewSet`、多个入口，以及构造函数返回的 `func()` 和 `error`。每次注入按类型复用实例，失败时逆序释放已创建的资源。

跨包类型按完整导入路径、类型名和指针层数匹配。同一个包在不同文件里可以有不同别名。两个导入包同名时，生成器会给后一个包的别名追加数字。仅用于组织集合的包不会出现在生成文件的导入列表里。

### 复合类型

构造函数和注入器的参数、返回值可以嵌套组合，例如 `map[string]client.Conn`、`map[keys.Key][]*model.Client` 和 `*[2][]*model.Client`。Map 键和值分别按声明包解析，导入别名不影响类型匹配。

数组长度支持整数文字和直接赋整数值的包级常量。例如 `const Width = 2` 时，`[Width]int` 和 `[2]int` 匹配，`[3]int` 是另一种类型。暂不计算 `iota` 和 `[1+1]int` 等常量表达式。支持空结构体 `struct{}` 和可变参数 `...T`。通道、带字段的匿名结构体和一般函数类型尚未支持。

### 接口绑定

在注入入口或嵌套的 `wire.NewSet` 中使用 `wire.Bind(new(Reader), new(*Client))`。值类型用 `new(Client)`。绑定所在集合必须提供对应的具体类型，入口也可以使用注入器参数。接口和具体类型共用同一实例，清理函数只执行一次。

生成器检查命名接口、方法签名、指针和值接收者，以及常见的嵌入方法。复杂的嵌入歧义、类型别名等仍需由 Go 编译器验证。

### 结构体注入

从 `v0.1.1` 起，可在 `wire.Build` 或 `wire.NewSet` 中使用 `wire.Struct`。

~~~go
wire.Struct(new(Config), "*")           // 注入全部可用字段
wire.Struct(new(Config), "Host", "Port") // 只注入列出的字段
~~~

同一个声明可提供 `Config` 和 `*Config`。全字段注入跳过带 `wire:"-"` 标签的字段。按名选择时，未选字段保留零值。跨包注入只能选择导出字段。所选字段的类型必须互不相同，依赖的实例和清理函数由当前注入器复用。

### 值注入与字段提取

~~~go
wire.Value("localhost")
wire.InterfaceValue(new(io.Reader), strings.NewReader("hello"))
wire.FieldsOf(new(*Config), "Host", "Port")
~~~

- `wire.Value` 支持常见字面量、包级变量、命名类型转换、结构体字面量及其指针。生成器会把表达式写入包级变量，在包初始化时求值。接口类型使用 `wire.InterfaceValue`。
- `wire.FieldsOf(new(Config), "Host")` 提供字段值。使用 `new(*Config)` 时还可以提供该字段的地址。父结构体必须来自注入器参数或其他 Provider。
- 注入函数体应只包含一次 `wire.Build(...)` 或 `panic(wire.Build(...))`，后面可以有一条 `return`。非法声明会在写入文件前报错。

### 其他限制

当前版本按语法和已加载的声明推导类型，不能代替完整的 Go 类型检查。泛型、类型别名、复杂表达式和嵌套变量遮蔽仍可能与原版有差异。生成后请运行目标包的测试。

## 验证

以下脚本在临时目录中运行。原版对照需要 Google Wire v0.7.0，错误用例需要 ripgrep。

~~~sh
go test -p=2 ./cmd/rs-wire
cargo build --locked
sh tests/style.sh
sh tests/upstream.sh
sh tests/check.sh target/debug/rs-wire sideeffect
sh tests/check.sh "$(command -v wire)"
sh tests/check.sh
sh tests/check.sh "$(command -v wire)" cross
sh tests/check.sh target/debug/rs-wire cross
sh tests/check.sh "$(command -v wire)" bind
sh tests/check.sh target/debug/rs-wire bind
sh tests/check.sh "$(command -v wire)" composite
sh tests/check.sh target/debug/rs-wire composite
sh tests/check.sh "$(command -v wire)" struct
sh tests/check.sh target/debug/rs-wire struct
sh tests/bind-errors.sh "$(command -v wire)"
sh tests/bind-errors.sh
sh tests/errors.sh
~~~

`tests/upstream.sh` 从 Go 模块缓存读取 Google Wire v0.7.0 官方测试集。43 个正例核对生成文件和程序输出（含一个不产生文件的案例），27 个反例检查错误退出和原文件保留，不要求诊断文案相同。`sideeffect` 另行验证匿名导入触发的注册逻辑。

`tests/style.sh` 在六组样本中逐字节比较两款工具独立生成的 `wire_gen.go`。五组生成对照命令分别使用原版 Wire 和 rs-wire 运行同包、跨包、接口绑定、复合类型和结构体注入测试。跨包样本包含两个同名 client 包、嵌套集合、共享依赖和失败回滚。绑定错误脚本检查错误绑定是否被拒绝、失败时原文件是否保留。最后一条检查缺失依赖、重复注册、循环依赖、数组长度不匹配和不支持的常量表达式，并核对失败时原文件保持不变。

## 发布流程

[GitHub Actions](https://github.com/MZmiao/rs-wire/actions/workflows/release.yml) 在拉取请求中验证启动器和生成器。推送到 `main` 后还会按平台构建原生程序，供维护者检查。

发布前，确保 `Cargo.toml` 与 `Cargo.lock` 中的项目版本一致，并确认目标提交的构建通过。推送对应的正式版本标签（`v主版本.次版本.修订号`）后，工作流核对版本，重新测试并构建五个平台。所有构建成功后，发布任务将可执行文件和 `SHA256SUMS` 一起上传到 GitHub Releases。
