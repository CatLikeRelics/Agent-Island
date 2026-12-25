# Windows 外设电量

从托盘菜单「外设电量」或灵动窗详情中的鼠标图标打开独立窗口。也可以使用 `Agent-Island.exe --peripherals`。显示总开关默认关闭。当前屏幕断开时使用主屏，保留原来的屏幕选择。任务栏靠 Explorer 的应用按钮边界定位，水平任务栏找不到有效锚点、自动隐藏或右侧空间不足时暂停显示。

Rust 将偏好写入应用数据的 `config.json`，C# 读取这些设置，并将枚举状态通过标准输出回传。每台设备可单独保存任务栏颜色。尚未选颜色的设备沿用原有全局色。设备名称和颜色绑定 Windows 的 USB 物理实例或蓝牙实例。同型号接收器若没有设备序列号，Windows 可能按 USB 拓扑分配实例标识，换 USB 口后可能需要重新设置。

Windows 桌面开发需要 .NET 10 SDK。安装包和便携版携带自包含的 C# 运行时，便携版的 `csharp-helper` 目录需和主程序一起保留。在工作树根目录运行以下命令可独立验证 C# 模块。

```powershell
.\scripts\prepare-peripheral-runtime.ps1 -Test
```

## 兼容表

下表列出 Windows 已接入的设备及连接模式。部署时按实际 HID 报告能力选择读取器，版本号显示为设备上报的 `bcdDevice`。下表的待实机验证均指待使用 Agent Island 与厂商软件复核。

| 型号 | USB 接收器 | 启用条件与状态 |
| --- | --- | --- |
| Razer Viper Ultimate、Viper Mini Signature Edition | `1532:007B`、`1532:009F`（依次） | 无编号 Feature 91B，经 HID 能力确认唯一可用集合，查询电量和充电。协议依据，待实机验证。 |
| Razer Viper V2 Pro 2.4G | `1532:00A6` rev 0100 | `MI_00`、`0001:0002`、Feature 91B。同设备的 `MI_01` 鼠标输入集合无电量 Feature。本机实读 100%，上报未充电。 |
| Razer Viper V2 Pro 有线 | `1532:00A5` rev 0100 | `MI_00`、`0001:0002`、Feature 91B。本机实读 100%，上报充电中。 |
| Razer Viper V3 HyperSpeed、V3 Pro、V3 Pro SE | `1532:00B8`、`1532:00C1`、`1532:00DF`（依次） | 同上。协议依据，待实机验证。 |
| Razer Viper V4 Pro | `1532:00E6` | `MI_03`、`000C:0001`、无编号 Feature 91B，仅查询电量。协议依据，待实机验证。 |
| Razer DeathAdder V2 Pro、V2 X HyperSpeed | `1532:007D`、`1532:009C`（依次） | 无编号 Feature 91B，查询电量和充电。协议依据，待实机验证。 |
| Razer DeathAdder V3 Pro、V3 HyperSpeed、V4 Pro | V3 Pro `1532:00B7`、`1532:00C3`，V3 HyperSpeed `1532:00C5`，V4 Pro `1532:00BF` | 同上。协议依据，待实机验证。 |
| ATK A9 PRO MAX 8K | `373B:1196` | `FFA0:0002`、双向 Report `0B/64B`、HECHI `getMouseInfo`。上游接口记录和合成测试帧，待实机验证。 |
| ATK HECHI 1K 接收器 | `373B:1148` | 同上。接收器型号已区分，HID 产品名明确包含 A9 PRO MAX 时才显示该型号。上游合成帧，待实机验证。 |
| ATK 8K NANO 接收器 | `373B:111B` rev 0167 | 匹配产品串，`MI_01`、`FF02:0002`、报告 `08/17B`，CompX 电量命令 04。本机实读 85%，上报未在充电。 |
| WOBKEY Rainy 75 有线 | `320F:5055` rev 0100 | 匹配产品串，`FF1C:0092`、报告 `04/64B`，查询命令 `1A 06`。本机实读 100%，上报未在充电。 |
| 共享 2.4G 键盘接收器 | `320F:5088` rev 0101 | `FF1C:0092`、报告 `04/64B`，使用公开记录中的 `1A 06` 查询。通用产品名保持原样，充电未知。本机验证接口，读取暂未收到回包。 |
| MCHOSE K7 Ultra | `3837:1001` | 精确产品名、`FF01:0001`、Feature 报告 `11/21B` 或 `11/65B`，连续两次有效回复须一致。协议依据，待实机验证。 |
| MCHOSE A7 V2 Ultra+ | `3837:100B` | 同一 Legacy Feature 布局，另核对本体 VID/PID `3837:4021`。MouseDock 有 85% 真机记录，Agent Island 待实机验证。 |
| MCHOSE A7 V3、Pro、Pro+、Ultra、Ultra+、V3-X、Magnetic | `3837:1014` 或 `3837:1018` | 精确产品名、`FF01:0001`、双向 Report `4D/64B`、核对本体 PID 和回包。Ultra+ 有公开的 42% 回包前缀及校验字节，其余依协议表，待实机验证。 |
| 其它 Viper／DeathAdder 接收器（含共享 HyperPolling `1532:00B3`）、其它 ATK A9、有线 HECHI `373B:1147`、其它 K7／A7 与蓝牙版 | — | 尚未接入厂商电量查询。 |

有效电量和采样时间写入配置目录下的 `config.battery-cache.json`，电量变化即保存。重启后识别到鼠标或接收器时，先显示缓存，然后查询设备。休眠、超时或无效回包时，设备列表和任务栏悬停提示标注「上次读数」。拔掉设备后，界面显示断开状态。未适配或从未成功读取的设备以状态和破折号显示。HECHI 和 Razer 的零占位按无读数处理。已明确在线的 MCHOSE 设备可显示真实的 0%。

每台设备独立刷新。鼠标活动会优先触发对应设备的新查询，短暂唤醒失败时安排一次快速重试。活动通知只用于识别设备，程序不读取坐标或按键数据。

在线设备明确上报正在充电时，圆环和三段式圆环右下角显示闪电，百分比样式在电池内部显示闪电。任务栏预览和样式卡片跟随预览设备，设备列表和任务栏悬停提示会显示「充电中」。上次读数不会保留充电标记。

Viper V2 Pro 两种连接用设备回传的出厂序列号识别鼠标。两种连接分别读到相同标识后共用设备名称、颜色和显示开关。应用只保存标识的哈希，同型号的不同鼠标分别显示。两种连接均可读时优先用有线数据。

协议测试使用上游公开字节和依据协议造出的边界样本。任务栏定位测试使用不同屏幕、DPI、图标边界和托盘障碍的模拟数据。

双屏 Windows 会话用隔离配置实测了副屏三种样式、屏幕切换和应用图标增减。副屏默认间距为 8 px，修改成 12 px 后实测为 12 px。临时应用图标出现和消失时组件相应移动，间距保持 8 px，焦点保持在原应用。主屏相邻位置已被现有组件占用，外设电量窗口按预期隐藏。

本机的 `1532:0529` USB 声卡和 `514C:4155` 通用 HID 未匹配已知电量接口。上述实机读数来自设备回包，未与厂商软件对照。

## 来源

- MouseDock（MIT）提供任务栏测量参考、Razer 只读 Feature 格式和 MCHOSE 型号记录。 [许可证](https://github.com/late-autumn-gif/mousedock/blob/main/LICENSE) · [A7 V2 Ultra+ 记录](https://github.com/late-autumn-gif/mousedock/blob/main/docs/MCHOSE-A7-V2-ULTRA-PLUS.md) · [A7 V3 记录](https://github.com/late-autumn-gif/mousedock/blob/main/docs/MCHOSE-A7-V3.md)
- Battery Hub（MIT）用于交叉核对 Razer 接收器与事务 ID、MCHOSE Legacy 命令。 [许可证](https://github.com/battery-hub/battery-hub/blob/main/LICENSE) · [Razer 接收器目录](https://github.com/battery-hub/battery-hub/blob/main/src/main/hid/drivers/razer-devices.js) · [MCHOSE 协议](https://github.com/battery-hub/battery-hub/blob/main/src/main/hid/drivers/mchose-mouse.js)
- 雷蛇 Viper V2 Pro 2.4G 接收器接口、已知读数和只读序列号查询。 [接收器 HID 列表](https://github.com/cngksy/wireless-battery/issues/15) · [MyFinder 电量记录](https://github.com/wushuai0802/myfinder-device-battery/issues/2005) · [OpenRazer 序列号查询](https://github.com/openrazer/openrazer/blob/master/driver/razerchromacommon.c) · [无效序列号案例](https://github.com/openrazer/openrazer/issues/2122)
- MyFinder Device Battery（AGPL-3.0）用于核对 HECHI、K7 和 Viper V4 的公开协议事实、接口约束和样本来源。 [许可证](https://github.com/wushuai0802/myfinder-device-battery/blob/main/LICENSE) · [兼容记录](https://github.com/wushuai0802/myfinder-device-battery/blob/main/docs/compatibility.md) · [A7 V3 Ultra+ 报文来源](https://github.com/wushuai0802/myfinder-device-battery/issues/276)
- Razer Battery Taskbar 未查到可复用的许可证。 [参考仓库](https://github.com/Tekk-Know/RazerBatteryTaskbar)
- 有线 Rainy 75 字段、共享键盘接收器和 ATK 111B 的接口及回包依据。 [MouseDock Rainy 协议](https://github.com/late-autumn-gif/mousedock/blob/main/docs/ATK-ZERO-RAINY75.md) · [Battery Hub 5088 记录](https://github.com/battery-hub/battery-hub/issues/407) · [ATK 111B 接口](https://github.com/ferloom/Wireless-Device-Battery-Monitor/issues/466) · [ATK 111B 读数](https://github.com/wushuai0802/myfinder-device-battery/issues/465)
- 活动触发读取的参考。 [MyFinder 鼠标活动检测](https://github.com/wushuai0802/myfinder-device-battery/blob/main/scripts/MouseActivity.cs) · [快速刷新调度](https://github.com/wushuai0802/myfinder-device-battery/blob/main/scripts/ActivityRefresh.cs) · [Windows Raw Input](https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-input)
