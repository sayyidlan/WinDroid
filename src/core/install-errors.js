'use strict';
/**
 * 安装失败错误码 → 大白话解释（内容就是手册 §6.2 的表，别两边各写一份改漏了）。
 *
 * 每个错误码三句话，报错弹窗直接拿去显示，用户不用再翻手册：
 *   meaning —— 这串英文到底是什么意思
 *   why     —— 为什么会撞上它
 *   fix     —— 照着做就能修好（一步一步，具体到点哪个按钮）
 *
 * 纯函数模块，不依赖 Electron，单测可直接 require。
 */
const INSTALL_ERRORS = {
  INSTALL_FAILED_NO_MATCHING_ABIS: {
    meaning: '这个应用只带了 ARM 手机用的原生库，当前系统镜像里没有 ARM 转译层，装不上。',
    why: '很多国产应用和游戏只编译了 ARM 版；WinDroid 默认用的 Google Play 镜像没有 ARM 转译，得换成带转译的兼容镜像才行。',
    fix: [
      '别急着重装——WinDroid 一般会自动换兼容镜像再试一次，等它跑完。',
      '如果还是失败：打开设置 → 运行时，确认当前镜像是“Google Play（兼容 ARM）”，然后点“一键完成”重新部署一次。',
      '再不行就换一个带 x86 库的应用版本（应用官网常有“x86”或“通用”包）。',
    ],
  },
  INSTALL_FAILED_OLDER_SDK: {
    meaning: '这个应用要求比 Android 14 更高的系统版本。',
    why: '应用最低要求写得比当前镜像高，系统版本不够就装不上。',
    fix: [
      'WinDroid 现在最高就是 Android 14（API 34），这个应用暂时装不了。',
      '去应用官网找一个旧版本（要求 Android 14 或更低的），那个能装。',
    ],
  },
  INSTALL_PARSE_FAILED_NO_CERTIFICATES: {
    meaning: 'APK 没有有效的签名，系统认不出它是谁做的，拒绝安装。',
    why: '包下载到一半断了、或者本来就是没签名的来路不明的包。',
    fix: [
      '把这个 APK 删了，重新下载一个完整的（看文件大小对不对得上官网写的）。',
      '只从应用官网或正规应用市场下 APK，别用网盘里来路不明的包。',
    ],
  },
  INSTALL_PARSE_FAILED_INCONSISTENT_CERTIFICATES: {
    meaning: '新包的签名和手机里已装的旧版对不上号，系统怕你被冒名顶替，拒绝覆盖安装。',
    why: '旧版和新版不是同一个作者签的名（比如旧版是官网的，新包是第三方改的）。',
    fix: [
      '先把旧版卸载干净：主界面右键这个应用 → 卸载。',
      '卸载完再装新包。注意：卸载会清空这个应用的数据，先备份存档。',
    ],
  },
  INSTALL_FAILED_UPDATE_INCOMPATIBLE: {
    meaning: '新包的签名和手机里已装的旧版对不上号，系统怕你被冒名顶替，拒绝覆盖安装。',
    why: '旧版和新版不是同一个作者签的名（比如旧版是官网的，新包是第三方改的）。',
    fix: [
      '先把旧版卸载干净：主界面右键这个应用 → 卸载。',
      '卸载完再装新包。注意：卸载会清空这个应用的数据，先备份存档。',
    ],
  },
  INSTALL_FAILED_VERSION_DOWNGRADE: {
    meaning: '手机里已经装了比这个包更新的版本，安卓不允许往低版本装。',
    why: '你手里这个 APK 的版本号比已装的旧，系统拒绝降级覆盖。',
    fix: [
      '要么装一个比已装版本更新的 APK。',
      '要么先卸载已装的版本再装这个旧包（卸载会清空应用数据，先备份）。',
    ],
  },
  INSTALL_FAILED_INSUFFICIENT_STORAGE: {
    meaning: '运行时磁盘空间不够了，装不下这个应用。',
    why: '系统镜像、应用数据和快照都存在运行时数据目录所在的盘里，那个盘满了。',
    fix: [
      '先清一清：设置 → 性能与资源 → 清理磁盘/删掉不用的应用。',
      '还是不够：设置 → 系统集成 → 数据目录，把运行时数据目录改到空间充足的盘（改完要重启 WinDroid）。',
    ],
  },
  INSTALL_FAILED_INVALID_APK: {
    meaning: 'APK 文件损坏或没下完整，系统打不开这个包。',
    why: '下载中途断了、或者文件被杀毒软件/网盘截了一刀。',
    fix: [
      '删掉这个 APK，重新下载一个完整的。',
      '下载时别挂代理、别中途暂停；下完对照一下官网标的文件大小。',
    ],
  },
  INSTALL_FAILED_INVALID_URI: {
    meaning: 'APK 的文件路径里有中文或特殊字符，安装器读不到这个文件。',
    why: '路径里带中文、空格、#、& 这些字符时，安卓安装器会认错路。',
    fix: [
      '把 APK 移到一个纯英文路径，比如 C:\\Apks\\，再双击安装。',
      '文件名也改成纯英文，别带中文和空格。',
    ],
  },
  INSTALL_FAILED_ALREADY_EXISTS: {
    meaning: '手机里已经装了一个同名但签名不同的应用，装不上第二个。',
    why: '同包名、不同签名，系统认为是两个不同作者的同名应用，拒绝共存。',
    fix: [
      '先卸载已装的那个：主界面右键这个应用 → 卸载。',
      '卸载完再装新的。注意备份存档，卸载会清空数据。',
    ],
  },
  INSTALL_FAILED_DEPRECATED_SDK_VERSION: {
    meaning: '这个应用是给很老很老的 Android 写的，系统默认不让装。',
    why: '应用的目标版本太老，Android 14 出于安全原因拦下了它。',
    fix: [
      'WinDroid 会自动用官方绕过参数帮你重试一次，等它跑完就行。',
      '如果还是不行，找这个应用的新版本（目标版本高一点的）。',
    ],
  },
  INSTALL_FAILED_TEST_ONLY: {
    meaning: '这是一个测试专用包，普通安装方式装不了。',
    why: '开发者打的测试包，系统要求必须加测试参数才能装。',
    fix: [
      'WinDroid 会自动加测试包参数重试一次，等它跑完就行。',
      '如果还是不行，找这个应用的正式版（非测试包）。',
    ],
  },
  INSTALL_FAILED_MISSING_SHARED_LIBRARY: {
    meaning: '这个应用要用到某台真手机/某个厂商才有的系统库，模拟器里没有。',
    why: '应用依赖特定厂商环境（比如某品牌手机的专属库），模拟器提供不了。',
    fix: [
      '这个应用在模拟器里基本跑不了，换一台真手机装它。',
      '或者找找这个应用有没有“通用版”/“模拟器版”。',
    ],
  },
  INSTALL_FAILED_USER_RESTRICTION: {
    meaning: '系统当前限制安装应用，被一道限制拦住了。',
    why: '运行时刚开机还没准备好、或者上一次状态没清干净。',
    fix: [
      '重启一次运行时：托盘右键 WinDroid → 重启运行时，等它完全开机（状态条显示 Android 14）。',
      '开机完成后再装一次。',
    ],
  },
  INSTALL_FAILED_CONFLICTING_PROVIDER: {
    meaning: '这个应用和已装的另一个应用抢同一个 ContentProvider 名字，冲突了。',
    why: '两个应用声明了相同的 Provider，系统不让它们共存。',
    fix: [
      '找到冲突的那个已装应用，先卸载它（通常是同系列的另一个版本）。',
      '卸载完再装这一个。',
    ],
  },
  INSTALL_FAILED_INTERNAL_ERROR: {
    meaning: '系统内部出错了，多半是空间不足、或者运行时还没开机完成就急着装。',
    why: '最常见就两个原因：盘满了，或者开机还没跑完就点了安装。',
    fix: [
      '先等运行时完全开机：状态条显示 Android 14 再动手。',
      '还是不行就重启一次运行时再试；顺带看一眼磁盘空间够不够。',
    ],
  },
};

/** 从一段原始报错文本里抠出 INSTALL_* 错误码（没有就返回 ''）。 */
function extractCode(raw) {
  const m = /INSTALL_[A-Z_]+/.exec(String(raw || ''));
  return m ? m[0] : '';
}

/**
 * 按原始报错查表：返回 { code, meaning, why, fix }，查不到返回 null
 * （调用方用 null 走通用兜底文案，别把原始报错原样丢给用户）。
 */
function describeInstallError(raw) {
  const code = extractCode(raw);
  if (!code) return null;
  const entry = INSTALL_ERRORS[code];
  if (!entry) return null;
  return { code, meaning: entry.meaning, why: entry.why, fix: entry.fix };
}

/**
 * 启动闪退（不是安装失败）：应用装上了，一打开就闪退。按崩溃日志里的
 * 关键词映射，同样是手册 §6.3 的内容，不用用户再去翻手册。
 * 顺序重要：先判更具体的 32 位库缺失，再判通用的翻译层崩溃。
 */
const LAUNCH_CRASHES = [
  {
    pattern: /UnsatisfiedLinkError|dlopen failed/i,
    code: 'APP_CRASHED',
    meaning: '应用要加载一个 .so 原生库文件，系统里没有能跑它的版本，启动就崩了。',
    why: '这个库是 32 位 ARM（armeabi-v7a）的，而当前翻译层只转 64 位 ARM（arm64-v8a）——微信这类应用就常卡在这里。',
    fix: [
      '先确认已用 Google Play 镜像：设置 → 实验室 → Google 环境开关开着，然后设置 → 运行时点“一键完成”重启一次。',
      '卸载这个应用，从官网或 Play 商店装最新版再试（新版常会带 64 位库）。',
      '还是闪退：这个应用目前和模拟器翻译层不兼容，换真手机装它，详见手册 6.3。',
    ],
  },
  {
    pattern: /DoBadTrampoline|libndk_translation|houdini|SIGABRT/i,
    code: 'APP_CRASHED',
    meaning: '应用启动后立刻崩了，崩溃日志指向 ARM 翻译层。',
    why: '应用的 ARM 原生库在翻译层里跑崩了：可能是反模拟检测、native hook 冲突，也可能是 32 位库问题。',
    fix: [
      '先确认已用 Google Play 镜像：设置 → 实验室 → Google 环境开关开着，然后设置 → 运行时点“一键完成”重启一次。',
      '卸载这个应用，装最新版再试一次。',
      '还是闪退：就是应用本身和翻译层不兼容，不是 WinDroid 故障，换真手机，详见手册 6.3。',
    ],
  },
];

/** 按崩溃日志查启动闪退表：返回 { code, meaning, why, fix }，查不到返回 null。 */
function describeLaunchCrash(raw) {
  const s = String(raw || '');
  for (const entry of LAUNCH_CRASHES) {
    if (entry.pattern.test(s)) {
      return { code: entry.code, meaning: entry.meaning, why: entry.why, fix: entry.fix };
    }
  }
  return null;
}

/**
 * 画面黑屏（不是安装失败、不是闪退）：应用装上了、进程也起来了，
 * 窗口就是一直黑，画面画不出来。v0.6.11 新增：微信在 RTX 4060 机器上就是这个表现。
 *
 * action: 'switchGpu' —— 报错弹窗会多一个「切换到软件渲染并重启」按钮，
 * 点了直接换渲染后端、重启运行时、重新打开当前应用，不用用户自己去设置里找。
 * 内容同样是手册 §6.15 的表，别两边各写一份改漏了。
 */
const RENDER_ERRORS = {
  RENDER_BLACK: {
    code: 'RENDER_BLACK',
    action: 'switchGpu',
    // 报错窗里的「打开手册」按钮直接落到黑屏章节 6.15，别再指到 6.2。
    manualTopic: 'render',
    meaning: '应用已经启动了，但窗口一直是黑的，画面画不出来。',
    why: '模拟器的硬件渲染在你这台电脑的显卡/驱动上不出画面：安卓系统本身是好的（能装应用、能启动应用），只是画面合成那一步卡住了，微信这类应用首帧就卡在这里，所以一直黑屏。',
    fix: [
      '点下面「切换到软件渲染并重启」：WinDroid 会换成软件渲染再开一次，画面一般就能出来（会比硬件渲染慢一点，但能用）。',
      '如果软件渲染也黑：更新一次显卡驱动再试，驱动太旧时硬件渲染和软件渲染都可能受影响。',
      '还是不行：打开设置 → 性能与资源，把「软件渲染主界面」也打开，重启后再开应用。',
    ],
  },
};

/** 按 RENDER_* 查黑屏表：返回 { code, action, meaning, why, fix }，查不到返回 null。 */
function describeRenderError(raw) {
  if (/RENDER_BLACK/.test(String(raw || ''))) {
    const e = RENDER_ERRORS.RENDER_BLACK;
    return { code: e.code, action: e.action, manualTopic: e.manualTopic, meaning: e.meaning, why: e.why, fix: e.fix };
  }
  return null;
}

/**
 * 报错弹窗统一入口：先按 INSTALL_* 错误码查安装表，再按崩溃关键词
 * 查启动闪退表，再按 RENDER_* 查黑屏表，三个都查不到返回 null
 * （调用方走通用兜底）。
 */
function describeAppError(raw) {
  return describeInstallError(raw) || describeLaunchCrash(raw) || describeRenderError(raw);
}

module.exports = { INSTALL_ERRORS, extractCode, describeInstallError, LAUNCH_CRASHES, describeLaunchCrash, RENDER_ERRORS, describeRenderError, describeAppError };
