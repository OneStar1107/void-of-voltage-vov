/* ==========================================================================
   ROG POWER · shared engine (core.js)
   Used by every skin. Skins only render; this file owns data + state + i18n.
   Classic script (no modules) so a page works from file:// too.

   Contract (see SPEC.md):
     RP.devices  RP.prefs  RP.wizard  RP.log
     RP.on(fn) / RP.emit(reason) / RP.setPref(k,v) / RP.getPref(k)
     RP.byId(id) / RP.states / RP.stateOf(d) / RP.label(d) / RP.remaining(d)
     RP.pinned() / RP.loose() / RP.pin(id,on) / RP.rename(id,name) / RP.hide(id,on)
     RP.refresh() / RP.history(d) / RP.notify(kind, dev, extra)
     RP.t(key, vars) / RP.lang / RP.setLang(l)
     RP.wizardSet(patch) / RP.wizardReset() / RP.wizardNext() / RP.wizardBack()
     RP.addLog(kind, zh, en) / RP.diagText() / RP.exportLog()
     RP.reset() / RP.fmtPct / RP.time / RP.minutesText / RP.escape
   ========================================================================== */
(function (global) {
  'use strict';

  var K = {
    prefs: 'rp.prefs.v3',
    devs: 'rp.devices.v3',
    wiz: 'rp.wizard.v3',
    log: 'rp.log.v3',
    pet: 'rp.pet.v1'
  };

  /* 品牌表：key 同时是 brand-marks.js 的标记 id。官方简化标（Simple Icons，CC0）
     与 VOV 自己的几何字标两种画法，在 brand-marks.js 里按品牌注明。 */
  var BRANDS = {
    /* 核心（已适配 / 有官方简化标） */
    rog: { zh: 'ROG', en: 'ROG', abbr: 'ROG', color: '#FF2D55' },
    logitech: { zh: '罗技', en: 'Logitech', abbr: 'LOG', color: '#00B8FC' },
    razer: { zh: '雷蛇', en: 'Razer', abbr: 'RAZ', color: '#44D62C' },
    steelseries: { zh: '赛睿', en: 'SteelSeries', abbr: 'SSC', color: '#FF8C32' },
    nintendo: { zh: '任天堂', en: 'Nintendo', abbr: 'NS', color: '#E60012' },
    xbox: { zh: 'Xbox', en: 'Xbox', abbr: 'XBX', color: '#107C10' },
    sony: { zh: '索尼', en: 'Sony', abbr: 'SNY', color: '#7C8CFF' },
    microsoft: { zh: '微软', en: 'Microsoft', abbr: 'MS', color: '#5E5E5E' },
    /* 国际一线 */
    hyperx: { zh: '极度未知', en: 'HyperX', abbr: 'HPX', color: '#E0002A' },
    kingston: { zh: '金士顿', en: 'Kingston', abbr: 'KGS', color: '#C8102E' },
    coolermaster: { zh: '酷冷至尊', en: 'Cooler Master', abbr: 'CM', color: '#1E9BD7' },
    corsair: { zh: '海盗船', en: 'Corsair', abbr: 'CRS', color: '#FFC400' },
    sennheiser: { zh: '森海塞尔', en: 'Sennheiser', abbr: 'SEN', color: '#0B5CFF' },
    poly: { zh: '缤特力', en: 'Poly', abbr: 'PLY', color: '#C8102E' },
    cherry: { zh: '樱桃', en: 'Cherry', abbr: 'CH', color: '#E4002B' },
    zowie: { zh: '卓威', en: 'ZOWIE', abbr: 'ZW', color: '#D0021B' },
    roccat: { zh: '冰豹', en: 'ROCCAT', abbr: 'RC', color: '#00AEEF' },
    epos: { zh: '音珀', en: 'EPOS', abbr: 'EP', color: '#0057B8' },
    beyerdynamic: { zh: '拜雅动力', en: 'Beyerdynamic', abbr: 'BD', color: '#1E1E1E' },
    moondrop: { zh: '水月雨', en: 'Moondrop', abbr: 'MD', color: '#5F6CAF' },
    edifier: { zh: '漫步者', en: 'Edifier', abbr: 'ED', color: '#2D3436' },
    turtlebeach: { zh: '乌龟海岸', en: 'Turtle Beach', abbr: 'TB', color: '#00A651' },
    somic: { zh: '硕美科', en: 'Somic', abbr: 'SM', color: '#0984E3' },
    hhkb: { zh: 'HHKB', en: 'HHKB', abbr: 'HK', color: '#4A4A4A' },
    realforce: { zh: '燃风', en: 'Realforce', abbr: 'RF', color: '#C0392B' },
    jellykey: { zh: 'Jelly Key', en: 'Jelly Key', abbr: 'JK', color: '#FD79A8' },
    matrix: { zh: 'Matrix', en: 'Matrix', abbr: 'MT', color: '#A29BFE' },
    scuf: { zh: 'SCUF', en: 'SCUF', abbr: 'SC', color: '#C8102E' },
    nacon: { zh: 'Nacon', en: 'Nacon', abbr: 'NC', color: '#0057B8' },
    powera: { zh: 'PowerA', en: 'PowerA', abbr: 'PA', color: '#2B2B2B' },
    hori: { zh: 'Hori', en: 'Hori', abbr: 'HO', color: '#E4002B' },
    pulsar: { zh: 'Pulsar', en: 'Pulsar', abbr: 'PU', color: '#7B61FF' },
    finalmouse: { zh: 'Finalmouse', en: 'Finalmouse', abbr: 'FM', color: '#E74C3C' },
    xtrfy: { zh: 'Xtrfy', en: 'Xtrfy', abbr: 'XT', color: '#FF3B30' },
    qpad: { zh: 'QPAD', en: 'QPAD', abbr: 'QP', color: '#00A878' },
    mionix: { zh: 'Mionix', en: 'Mionix', abbr: 'MX', color: '#9B59B6' },
    delux: { zh: '多彩', en: 'Delux', abbr: 'DX', color: '#E67E22' },
    raijintek: { zh: '雷迦', en: 'Raijintek', abbr: 'RJ', color: '#2C3E50' },
    wooting: { zh: 'Wooting', en: 'Wooting', abbr: 'WO', color: '#00A3E0' },
    /* 国产 / 客制化 */
    dareu: { zh: '达尔优', en: 'DAREU', abbr: 'D', color: '#FF6A00' },
    rapoo: { zh: '雷柏', en: 'Rapoo', abbr: 'RP', color: '#3B7BD8' },
    a4tech: { zh: '双飞燕', en: 'A4Tech', abbr: 'A4', color: '#D8262C' },
    bloody: { zh: '血手幽灵', en: 'Bloody', abbr: 'BL', color: '#C8102E' },
    mchose: { zh: '迈从', en: 'MCHOSE', abbr: 'MCH', color: '#9B8CFF' },
    atk: { zh: 'ATK', en: 'ATK', abbr: 'AK', color: '#6C5CE7' },
    langtu: { zh: '狼途', en: 'LANGTU', abbr: 'LT', color: '#2D9CDB' },
    qianxingzhe: { zh: '前行者', en: 'QIANXINGZHE', abbr: 'QZ', color: '#34C759' },
    machenike: { zh: '机械师', en: 'Machenike', abbr: 'MK', color: '#F5A623' },
    vgn: { zh: 'VGN', en: 'VGN', abbr: 'VG', color: '#8E44AD' },
    darmoshark: { zh: '达摩鲨', en: 'Darmoshark', abbr: 'DS', color: '#16A085' },
    fl: { zh: '腹灵', en: 'FL·ESPORTS', abbr: 'FL', color: '#FF4D6D' },
    iqunix: { zh: 'IQUNIX', en: 'IQUNIX', abbr: 'IQ', color: '#1ABC9C' },
    kzzi: { zh: '珂芝', en: 'KZZI', abbr: 'KZ', color: '#F368E0' },
    royal: { zh: '皇家克拉奇', en: 'Royal Kludge', abbr: 'RK', color: '#E84393' },
    hexcore: { zh: '黑峡谷', en: 'Hexcore', abbr: 'HC', color: '#34495E' },
    ajazz: { zh: '黑爵', en: 'Ajazz', abbr: 'AJ', color: '#FF9F1C' },
    niz: { zh: '宁芝', en: 'NiZ', abbr: 'NZ', color: '#8E9BFF' },
    percent: { zh: 'Percent Studio', en: 'Percent Studio', abbr: 'PC', color: '#00B894' },
    owlab: { zh: 'OwLab', en: 'OwLab', abbr: 'OW', color: '#0984E3' },
    qwertykeys: { zh: 'QwertyKeys', en: 'QwertyKeys', abbr: 'QK', color: '#6C5CE7' },
    lemokey: { zh: 'Lemokey', en: 'Lemokey', abbr: 'LK', color: '#00CEC9' },
    zirnex: { zh: 'ZIRNEX', en: 'ZIRNEX', abbr: 'ZX', color: '#B2BEC3' },
    keychron: { zh: '渴创', en: 'Keychron', abbr: 'KC', color: '#FF7A00' },
    newmen: { zh: '纽曼', en: 'Newmen', abbr: 'NM', color: '#E17055' },
    siberia: { zh: '西伯利亚', en: 'XIBERIA', abbr: 'XIB', color: '#4F7CFF' },
    ikf: { zh: 'iKF', en: 'iKF', abbr: 'IK', color: '#6D4AFF' },
    wizzar: { zh: '威泽', en: 'WIZZAR', abbr: 'WZ', color: '#00B8D9' },
    '8bitdo': { zh: '八位堂', en: '8BitDo', abbr: '8B', color: '#E2231A' },
    betop: { zh: '北通', en: 'Betop', abbr: 'BT', color: '#FF4D00' },
    flydigi: { zh: '飞智', en: 'FlyDigi', abbr: 'FLY', color: '#FF6A00' },
    gamesir: { zh: '盖世小鸡', en: 'GameSir', abbr: 'GS', color: '#FF6B00' },
    zhidong: { zh: '致动', en: 'Zhidong', abbr: 'ZD', color: '#27AE60' },
    gulikit: { zh: '谷粒', en: 'GuliKit', abbr: 'GK', color: '#F39C12' },
    mobapad: { zh: '魔派', en: 'Mobapad', abbr: 'MP', color: '#FF477E' },
    yihu: { zh: '奕狐', en: 'Yihu', abbr: 'YH', color: '#12A594' },
    alienware: { zh: '外星人', en: 'Alienware', abbr: 'AW', color: '#5413B8' },
    /* 0.12.2 扩展品牌（从 0.12.2 的 brands.json 补回，保持源表一致） */
    apple: { zh: '苹果', en: 'Apple', abbr: 'APL', color: '#A2AAAD' },
    beats: { zh: 'Beats', en: 'Beats', abbr: 'BTS', color: '#D71920' },
    aula: { zh: '狼蛛', en: 'AULA', abbr: 'AUL', color: '#FF6A00' },
    evision: { zh: 'EVision', en: 'EVision', abbr: 'EVS', color: '#2F6BFF' },
    skn: { zh: 'SKN', en: 'SKN', abbr: 'SKN', color: '#00B3A4' },
    jingzao: { zh: '京造', en: 'Jingzao', abbr: 'JZ', color: '#E4393C' },
    jamesdonkey: { zh: '贱驴', en: 'JamesDonkey', abbr: 'JM', color: '#F2C200' },
    misiom: { zh: '觅声', en: 'Misiom', abbr: 'MIS', color: '#8A5CF6' },
    pmo: { zh: 'PMO', en: 'PMO', abbr: 'PMO', color: '#E05A2B' },
    wob: { zh: 'WOB', en: 'WOBKEY', abbr: 'WOB', color: '#7C3AED' },
    ticktype: { zh: '塔塔次方', en: 'TickType', abbr: 'TT', color: '#00A3FF' },
    rose: { zh: '弱水时砂', en: 'Rose Technics', abbr: 'ROS', color: '#E091B0' },
    glorious: { zh: 'Glorious', en: 'Glorious', abbr: 'GLO', color: '#B8B8C8' },
    thunderobot: { zh: '雷神', en: 'ThundeRobot', abbr: 'TR', color: '#00A8E8' },
    kysona: { zh: 'Kysona', en: 'Kysona', abbr: 'KYS', color: '#FF5C8A' },
    scyrox: { zh: '赛洛斯', en: 'Scyrox', abbr: 'SCY', color: '#00C2A8' },
    angrymiao: { zh: '怒喵', en: 'Angry Miao', abbr: 'AM', color: '#FF4D00' },
    shanwan: { zh: '山湾', en: 'ShanWan', abbr: 'SW', color: '#3D7EFF' },
    hp: { zh: '惠普', en: 'HP', abbr: 'HP', color: '#0096D6' },
    jabra: { zh: '捷波朗', en: 'Jabra', abbr: 'JAB', color: '#0072CE' },
    skullcandy: { zh: 'Skullcandy', en: 'Skullcandy', abbr: 'SKC', color: '#111111' },
    jbl: { zh: 'JBL', en: 'JBL', abbr: 'JBL', color: '#FF6600' },
    akg: { zh: 'AKG', en: 'AKG', abbr: 'AKG', color: '#E60012' },
    audeze: { zh: 'Audeze', en: 'Audeze', abbr: 'AUD', color: '#8B1E3F' },
    lenovo: { zh: '联想', en: 'Lenovo', abbr: 'LEN', color: '#E2231A' },
    xiaomi: { zh: '小米', en: 'Xiaomi', abbr: 'MI', color: '#FF6900' },
    aigo: { zh: '爱国者', en: 'aigo', abbr: 'AIG', color: '#E03F28' },
    lofree: { zh: '洛斐', en: 'Lofree', abbr: 'LOF', color: '#D98B8B' },
    akko: { zh: '艾酷', en: 'Akko', abbr: 'AKK', color: '#3A7AFE' },
    monsgeek: { zh: '魔极客', en: 'MonsGeek', abbr: 'MG', color: '#F2545B' },
    lamzu: { zh: '兰族', en: 'LAMZU', abbr: 'LAM', color: '#2BD9C9' },
    wlmouse: { zh: '影魔', en: 'WLmouse', abbr: 'WLM', color: '#9B59B6' },
    gwolves: { zh: 'G-Wolves', en: 'G-Wolves', abbr: 'GWL', color: '#7C3AED' },
    endgamegear: { zh: 'Endgame Gear', en: 'Endgame Gear', abbr: 'EGG', color: '#D91E18' },
    nzxt: { zh: 'NZXT', en: 'NZXT', abbr: 'NZX', color: '#5C2D91' },
    redragon: { zh: '红龙', en: 'Redragon', abbr: 'RD', color: '#C8102E' },
    attackshark: { zh: '攻击鲨', en: 'Attack Shark', abbr: 'AS', color: '#FF5A1F' },
    inphic: { zh: '英菲克', en: 'Inphic', abbr: 'INP', color: '#00AEEF' },
    irocks: { zh: '艾芮克', en: 'i-Rocks', abbr: 'IR', color: '#E60012' },
    valkyrie: { zh: '瓦尔基里', en: 'Valkyrie', abbr: 'VAL', color: '#C8102E' },
    colorful: { zh: '七彩虹', en: 'Colorful', abbr: 'COL', color: '#E60012' },
    ganss: { zh: '高斯', en: 'GANSS', abbr: 'GAN', color: '#333333' },
    xinmeng: { zh: '新盟', en: 'XINMENG', abbr: 'XM', color: '#3A86FF' },
    weikav: { zh: '维咖', en: 'WEIKAV', abbr: 'WK', color: '#8B5CF6' },
    monka: { zh: '魔咖', en: 'Monka', abbr: 'MON', color: '#FF7A00' },
    firstplayer: { zh: '首席玩家', en: '1STPLAYER', abbr: 'FSP', color: '#E63946' },
    durgod: { zh: '杜伽', en: 'DURGOD', abbr: 'DG', color: '#2D3436' },
    nuphy: { zh: 'NuPhy', en: 'NuPhy', abbr: 'NUP', color: '#00B894' },
    royalaxe: { zh: '御斧', en: 'ROYALAXE', abbr: 'RAX', color: '#C0392B' },
    togar: { zh: '图阁', en: 'TOGAR', abbr: 'TOG', color: '#34495E' },
    waizowl: { zh: '唯硕', en: 'Waizowl', abbr: 'WAI', color: '#6C5CE7' },
    leobog: { zh: '凌豹', en: 'LEOBOG', abbr: 'LB', color: '#8E44AD' },
    fantech: { zh: 'Fantech', en: 'Fantech', abbr: 'FT', color: '#00B8D9' },
    zebronics: { zh: 'Zebronics', en: 'Zebronics', abbr: 'ZEB', color: '#0072CE' },
    vaxee: { zh: 'VAXEE', en: 'VAXEE', abbr: 'VAX', color: '#7A5CFF' },
    zygen: { zh: 'ZYGEN', en: 'ZYGEN', abbr: 'ZYG', color: '#00A6A6' },
    metapanda: { zh: 'Metapanda', en: 'Metapanda', abbr: 'MTP', color: '#16A085' },
    unknown: { zh: '未知', en: 'Unknown', abbr: '?', color: '#8A8A93' }
  };

  var DEFAULT_DEVICES = [
    { id: 'd1', name: { zh: '战刃 3', en: 'Gladius III' }, brand: 'rog',
      type: 'mouse', conn: 'multi', bt: '2.4G', battery: 86, charging: false,
      asleep: false, pinned: true, trust: 'verified', drain: 1.7,
      provider: 'ASUS Omni · report 0x02', vidpid: '0B05:1ACE', seen: 0 },
    { id: 'd2', name: { zh: 'G PRO X Superlight 2', en: 'G PRO X Superlight 2' }, brand: 'logitech',
      type: 'mouse', conn: 'rf', bt: 'Lightspeed', battery: 94, charging: false,
      asleep: false, pinned: true, trust: 'documented', drain: 1.1,
      provider: 'HID++ 2.0 · 0x1001', vidpid: '046D:C094', seen: 0 },
    { id: 'd3', name: { zh: '夜魔 X', en: 'Azoth X' }, brand: 'rog',
      type: 'keyboard', conn: 'rf', bt: '2.4G', battery: 59, charging: true,
      asleep: false, pinned: true, trust: 'verified', drain: 2.4,
      provider: 'ASUS Omni · report 0x03', vidpid: '0B05:1ACE', seen: 0 },
    { id: 'd4', name: { zh: 'BlackShark V3 Pro', en: 'BlackShark V3 Pro' }, brand: 'razer',
      type: 'headset', conn: 'rf', bt: '2.4G', battery: 15, charging: false,
      asleep: false, pinned: true, trust: 'documented', drain: 3.1,
      provider: 'Razer vendor HID · 0x1F', vidpid: '1532:0576', seen: 0 },
    { id: 'd5', name: { zh: 'Switch Pro 手柄', en: 'Switch Pro Controller' }, brand: 'nintendo',
      type: 'gamepad', conn: 'bt', bt: 'Bluetooth', battery: 42, charging: false,
      asleep: true, pinned: false, trust: 'documented', drain: 2.0,
      provider: 'Windows PnP · DEVPKEY_Bluetooth_Battery', vidpid: '057E:2009', seen: 40 },
    { id: 'd12', name: { zh: '西伯利亚 T7GT', en: 'XIBERIA T7GT' }, brand: 'siberia',
      type: 'headset', conn: 'rf', bt: '2.4G', battery: 78, charging: false,
      asleep: false, pinned: false, trust: 'documented', drain: 2.6,
      provider: 'XIBERIA vendor HID · 0x2A', vidpid: '35F0:0007', seen: 0 },
    { id: 'd6', name: { zh: '未知接收器', en: 'Unknown receiver' }, brand: 'unknown',
      type: 'receiver', conn: 'rf', bt: '2.4G', battery: null, charging: false,
      asleep: false, pinned: false, trust: 'unknown', drain: 2.2,
      provider: '未识别 · 尚未适配', vidpid: '373B:1059', seen: 0 },
    { id: 'd7', name: { zh: 'Apex Pro TKL', en: 'Apex Pro TKL' }, brand: 'steelseries',
      type: 'keyboard', conn: 'bt', bt: 'Bluetooth', battery: 72, charging: false,
      asleep: false, pinned: false, trust: 'documented', drain: 1.4,
      provider: 'SteelSeries vendor HID', vidpid: '1038:1610', seen: 0 },
    { id: 'd8', name: { zh: 'K99 v2', en: 'K99 v2' }, brand: 'mchose',
      type: 'keyboard', conn: 'rf', bt: '2.4G', battery: 34, charging: false,
      asleep: false, pinned: false, trust: 'estimated', drain: 2.6,
      provider: '标准 HID Battery Strength', vidpid: '373B:1059', seen: 0 },
    { id: 'd9', name: { zh: 'DualSense 无线', en: 'DualSense Wireless' }, brand: 'sony',
      type: 'gamepad', conn: 'bt', bt: 'Bluetooth', battery: 100, charging: false,
      asleep: false, pinned: false, trust: 'documented', drain: 4.4,
      provider: 'HID · 电池字节', vidpid: '054C:0CE6', seen: 0 },
    { id: 'd10', name: { zh: 'G502 X Plus', en: 'G502 X Plus' }, brand: 'logitech',
      type: 'mouse', conn: 'rf', bt: 'Lightspeed', battery: 8, charging: false,
      asleep: false, pinned: false, trust: 'documented', drain: 2.9,
      provider: 'HID++ 2.0 · 0x1000', vidpid: '046D:C099', seen: 0 }
  ];

  var HOSTS = { d1: 'ROG 幻 16', d2: 'ROG 幻 16', d3: 'ROG 幻 16', d4: 'ROG 幻 16',
                d5: 'Switch OLED', d6: 'ROG 幻 16', d7: 'ROG 幻 16', d8: 'Windows 11',
                d9: 'ROG 幻 16', d10: 'ROG 幻 16' };
  DEFAULT_DEVICES.forEach(function (d) { if (!d.host) d.host = HOSTS[d.id] || ''; });

  var PETS = [
    { id: 'slime', zh: '史莱姆', en: 'Slime',  glyph: '◕' },
    { id: 'ghost', zh: '小幽灵', en: 'Ghost',  glyph: 'ʕ' },
    { id: 'cat',   zh: '电量猫', en: 'Cat',    glyph: 'ᓚ' },
    { id: 'robot', zh: '小机器人', en: 'Robot', glyph: '▣' }
  ];

  var DEFAULT_PREFS = {
    lang: 'zh',
    /* appearance */
    skin: 'void',              // this page's own skin id, informational
    trayForm: 'chip',          // chip | capsule | ring | dial
    panelAccent: 0,            // 3 dots in the panel
    widgetForm: 'multi',       // multi | ring | squircle | capsule | battery | digits
    widgetSize: 'm',           // s | m | l
    widgetLocked: true,
    widgetClickThrough: false,
    widgetAnim: true,
   widgetFilter: 'all',       // all | featured（全部 / 精选）
   widgetOpacity: 72,         // 20..100 · desktop widget surface opacity (%)
    widgetTopmost: false,      // always on top (default off)
    ringStyle: 'continuous',   // continuous | segmented（连续 / 三段弧）
    displayMode: 'card',       // card | taskbar | right（卡片窗 / 任务栏 / 屏幕右侧）
    surfaces: 'both',          // both | taskbar | tray（任务栏芯片 / 托盘图标 / 两处都显示）
   trayGlyph: true,           // 托盘图标上标出外设类型（鼠标 / 键盘 / 耳机 …）
    miniBar: false,            // 任务栏旁的迷你条
    pet: 'none',               // none | slime | ghost | cat | robot（角色组件）
    pairedName: true,          // 面板里显示已配对的主机名
    displayTarget: 'primary',  // primary | secondary | all（任务栏电量区与小组件所在显示器）
    followSystem: true,
    /* reading */
    refreshMin: 5,             // 1 | 5 | 15 | 30
    chargeBoost: true,
    sleepBackoff: true,
    /* alerts */
    notifyEnabled: true,
    threshold: 20,             // 15 | 20 | 30
    fullAlert: false,
    chargeAlert: true,          // 开始充电时提醒一次（每台设备每次充电一次）
    dndEnabled: false,
    dndFrom: '23:00',
    dndTo: '08:00',
    gameDefer: true,
    /* general */
    autostart: true,
    startMin: true,           // 启动后最小化到托盘（关掉时手动启动会弹一次面板）
    ctrlK: true,
    reduceMotion: false,
    /* update */
    updateCheckOnLaunch: true, // 每次打开 VOV 静默检查一次 GitHub 发行版
    /* locked by design, shown as read-only in the UI */
    readOnly: true,
    telemetry: false
  };


  var BRAND_MARK = {
    rog: '<path d="M21.3906 5.5833c-1.3467.0115-3.4338.19541-5.9375.97657-1.6024.49851-3.916 2.74203-8.22459 6.90823-.56973.3204-2.67017-.8912-3.88085-1.461 0 0 1.9929 3.1699 2.70507 4.0957 1.06825 1.46 3.02735 2.3145 3.02735 2.3145-.17804-.1781-1.53019-1.6029-1.92188-2.4219-.24926-.3917.03418-.9624 1.95703-2.3867C10.86 12.3268 17.0569 7.09358 23.0391 5.66924c0 0-.601-.09488-1.6485-.08593V5.5833ZM24 7.7708c-2.0653.21366-4.06.81878-5.9473 1.70899C14.2783 11.2602 7.9043 15.8177 7.9043 15.8177c.28486.178.5706.3556.85546.498 3.06234 1.3531 7.58484 2.1716 8.43944 1.8867 2.3858-.7833 5.056-5.8026 5.875-8.1172 0 0-2.4933.9968-5.0215 2.1719-2.1009.9971-4.414 2.1368-4.414 2.1368l5.875-1.7813s-1.5676 3.7036-3.6328 4.1309c-2.0653.4273-5.6973-1.0332-5.6973-1.0332.2849-.2493 4.1302-3.0629 13.1035-6.73051.3917-.28487.6417-.74608.7129-1.20898V7.7708ZM0 11.2942c.35608.9615.8194 1.8525 1.35352 2.7071.64094.819 3.27477 1.4952 3.63086 1.5664C3.34638 14.4282 0 11.2942 0 11.2942Z"/>',
    logitech: '<path d="M12.5664 0C10.9101 0 9.352.3143 7.8887.9414c-1.4794.6271-2.766 1.483-3.8594 2.5684-1.0935 1.0854-1.9549 2.359-2.582 3.8222-.6432 1.4473-.9575 3-.9414 4.6563 0 1.6563.3142 3.2164.9414 4.6797.8537 1.9702 2.6764 4.7711 6.4414 6.3672C9.352 23.6784 10.91 24 12.5664 24v-4.9922c-.9809 0-1.8977-.1848-2.75-.5547-1.6852-.7313-2.9903-2.0167-3.7383-3.7402-.7467-1.7207-.736-3.755 0-5.4512.737-1.6981 2.0318-2.9977 3.7383-3.7383.8523-.3698 1.7691-.5546 2.75-.5546Zm.17 9.8418v4.9434h5.8124v5.8144h4.9453V9.8418Z"/>',
    razer: '<path d="M23.4 0a.385.385 0 00-.278.125L22.91.35l-.401.182a.711.711 0 00-.417 0 .305.305 0 01-.171 0 1.005 1.005 0 00-.567 0A.936.936 0 0021 .596a.877.877 0 00-.412.337l-.037.048a1.246 1.246 0 00-.898.684 1.07 1.07 0 00-.07.225 1.935 1.935 0 00-.337-.193 2.026 2.026 0 00-2.063.305 2.08 2.08 0 00-.69 2.139c.086.376.23.737.428 1.069.496.776 1.079 1.494 1.737 2.138.526.512.996 1.078 1.401 1.69l.053.096c.396.754.321 1.31-.219 1.647a1.358 1.358 0 01-.572.198 2.491 2.491 0 00-.144-2.07 2.342 2.342 0 00-.3-.406c-.79-.866-1.63-.674-1.962-.449a.385.385 0 00-.15.455l.027.058a.385.385 0 00.38.188 1.07 1.07 0 01.962.582c.23.384.23.862 0 1.246a4.812 4.812 0 01-.534-.535l-.07-.07-.037-.042a3.368 3.368 0 00-1.92-1.208 3.09 3.09 0 00-.406-1.455 4.368 4.368 0 00-1.358-1.48 2.673 2.673 0 00-.267-.16 3.085 3.085 0 00-2.251-2.717 2.7 2.7 0 00-2.968 1.139c-.053.086-.112.171-.165.267a12.26 12.26 0 00-1.038 2.78 11.64 11.64 0 01-.775 2.187l-.059.107c-.213.374-.406.583-.609.647a.406.406 0 01-.374-.064c-.203-.14-.155-.423 0-.973a3.33 3.33 0 00.128-.45c.07-.33-.005-.673-.203-.946a1.07 1.07 0 00-.786-.411c-.49-.018-.94.27-1.128.722l-.08.15a.968.968 0 00-.316-.46.936.936 0 00-.294-.129 1.016 1.016 0 00-.535-.198.342.342 0 01-.17-.053.711.711 0 00-.434-.097l-.326-.256-.144-.278c-.18-.35-.707-.238-.727.155a.385.385 0 00.032.727l.305.075.342.267c.026.14.093.268.192.37.043.04.072.092.086.149.058.184.167.347.315.47a.877.877 0 00.727.465h.06c.262.313.662.477 1.068.439a1.07 1.07 0 00.23-.054 1.935 1.935 0 000 .38 2.026 2.026 0 001.3 1.636 2.08 2.08 0 002.208-.481c.276-.26.51-.562.695-.893.422-.817.75-1.68.978-2.572.179-.711.433-1.401.76-2.058l.058-.096c.454-.722.973-.936 1.535-.637.18.096.338.231.46.396-.714.12-1.34.543-1.717 1.16-.084.146-.152.3-.203.46-.353 1.117.23 1.748.593 1.925.16.077.353.035.466-.102l.037-.053a.385.385 0 000-.423 1.07 1.07 0 010-1.128c.218-.384.627-.62 1.07-.615-.04.245-.1.486-.177.722l-.034.093a3.533 3.533 0 00-.084 2.324 3.09 3.09 0 00-1.07 1.07 4.368 4.368 0 00-.603 1.913 2.674 2.674 0 000 .31 3.085 3.085 0 00-1.23 3.31 2.7 2.7 0 002.47 2h.31a12.26 12.26 0 002.925-.493 11.64 11.64 0 012.283-.422h.117c.304-.037.61.035.866.203.102.09.152.224.134.358 0 .246-.289.348-.855.466a3.33 3.33 0 00-.45.117 1.192 1.192 0 00-.721.647 1.07 1.07 0 00.037.888c.229.435.704.683 1.193.62h.165a.968.968 0 00-.235.502.936.936 0 000 .364c-.019.183.013.368.091.535.03.054.045.115.043.176-.002.151.045.3.133.422l-.058.412-.166.262a.385.385 0 00.497.535c.287.265.74-.016.63-.39l-.085-.3.064-.433a.711.711 0 00.22-.353.305.305 0 01.085-.15c.131-.141.218-.318.252-.508a.936.936 0 00.122-.336.877.877 0 00-.085-.535v-.053c.134-.376.08-.794-.144-1.123a1.07 1.07 0 00-.16-.171c.115-.05.226-.11.33-.182a2.026 2.026 0 00.77-1.94 2.08 2.08 0 00-1.518-1.674 3.71 3.71 0 00-1.123-.155c-.919.043-1.83.19-2.716.438-.697.198-1.414.322-2.138.369h-.112c-.85-.032-1.294-.374-1.316-1.01-.007-.204.031-.407.113-.594.459.559 1.138.89 1.86.909.17 0 .338-.018.503-.054 1.144-.25 1.4-1.069 1.374-1.475a.385.385 0 00-.321-.353h-.064a.385.385 0 00-.353.235 1.07 1.07 0 01-.984.535 1.214 1.214 0 01-1.069-.631c.233-.088.473-.158.716-.209h.155a3.368 3.368 0 002.01-1.069c.449.243.95.372 1.46.374.679.01 1.35-.138 1.962-.433.094-.044.185-.094.273-.15a3.085 3.085 0 003.48-.587 2.7 2.7 0 00.498-3.139 6.884 6.884 0 00-.15-.273 12.259 12.259 0 00-1.887-2.288 11.64 11.64 0 01-1.508-1.764l-.064-.102a1.294 1.294 0 01-.257-.85.406.406 0 01.16-.267c.225-.107.444.08.83.508.1.118.21.228.326.331.25.225.584.334.92.3a1.07 1.07 0 00.748-.476c.263-.416.24-.951-.06-1.342l-.085-.145c.18.035.365.019.535-.048a.936.936 0 00.32-.197c.178-.076.33-.2.44-.359a.342.342 0 01.133-.123.711.711 0 00.3-.326l.384-.155h.31a.385.385 0 00.353-.577l-.005.01a.385.385 0 00-.118-.128A.385.385 0 0023.4 0zm.006.398l-.187.315.347.086-.395.005-.658.262a.262.262 0 01-.171.262c-.316.182-.198.321-.583.487-.08.032-.107.101-.256.176-.15.075-.407-.027-.535 0a.32.32 0 00-.203.535c.085.144.486.679.192 1.112a.711.711 0 01-1.107.102c-.368-.305-.866-1.214-1.577-.877-.71.336-.502 1.128-.085 1.796.882 1.39 2.705 2.673 3.523 4.277 1 2-1.107 4.336-3.673 3.117a2.326 2.326 0 01-.396.24c-1.069.535-2.512.578-3.395-.117-.395.941-1.79 1.182-2.031 1.24-.423.08-.832.22-1.214.418.487 1.614 2.47 1.454 2.908.427 0 0 .054.824-1.069 1.07a2.139 2.139 0 01-2.288-1.16c-.33.346-.507.81-.492 1.288.027.69.46 1.337 1.69 1.385 1.662.064 4.25-1.203 6.014-.669 1.344.335 1.723 2.065.642 2.93a2.732 2.732 0 01-1.23.385c-.182.01-.198.091-.181.145.016.053.117.053.278.053.582-.053 1.208.283.93 1.166-.043.123.155.352.117.534-.053.262-.112.203-.112.289-.07.412-.235.326-.337.679a.257.257 0 01-.203.208l-.101.706.112.38-.182-.321-.251.257.214-.332.101-.7a.262.262 0 01-.16-.267c0-.364-.182-.332-.128-.75.037-.085 0-.042 0-.31.016-.186.23-.341.272-.48.043-.14.054-.45-.369-.45-.198.006-.85.075-1.069-.39a.711.711 0 01.465-1.01c.45-.16 1.497-.123 1.556-.91.059-.785-.727-.999-1.513-.972-1.657.059-3.663 1.01-5.48.903-2.23-.128-3.198-3.133-.861-4.737a2.326 2.326 0 010-.465c.09-1.219.77-2.47 1.812-2.85-.593-.818-.128-2.149-.058-2.384.135-.4.213-.818.23-1.24-1.642-.37-2.497 1.411-1.824 2.304 0 0-.743-.369-.395-1.465a2.139 2.139 0 012.138-1.4 1.786 1.786 0 00-.871-1.07c-.61-.3-1.385-.267-2.043.77-.887 1.411-1.063 4.293-2.427 5.544-.961 1-2.652.463-2.86-.909a2.732 2.732 0 01.278-1.256c.08-.166.032-.214-.038-.23-.07-.016-.123.07-.187.214a.823.823 0 01-1.475.224c-.097-.107-.342.006-.535-.17-.192-.177-.128-.188-.192-.241-.321-.273-.16-.375-.418-.636a.257.257 0 01-.08-.284L.796 7.2.41 7.102h.38l-.102-.347.182.353.534.438a.262.262 0 01.31 0c.321.182.38.01.717.262.07.054.133.027.283.134.15.107.187.374.278.476a.32.32 0 00.572-.096c.086-.193.332-.77.866-.728.457.027.77.47.642.91-.091.47-.652 1.357 0 1.801.652.444 1.235-.134 1.604-.829.775-1.46.957-3.678 1.957-5.202 1.23-1.887 4.309-1.224 4.533 1.604.145.06.283.136.412.225 1.032.69 1.759 1.924 1.567 2.994 1.02-.129 1.919.957 2.09 1.138.28.328.606.612.968.845 1.165-1.23.037-2.865-1.07-2.732 0 0 .69-.46 1.466.39.61.728.666 1.772.139 2.561.465.113.956.034 1.363-.219.583-.353.925-1.07.353-2.138-.776-1.476-3.187-3.075-3.588-4.876-.384-1.333.928-2.528 2.219-2.021.38.21.705.51.946.871.102.155.166.134.214.086.048-.048-.005-.14-.096-.268a.823.823 0 01.534-1.39c.145-.027.161-.289.418-.374.256-.086.23-.016.31-.048.395-.15.406.043.759-.048.1-.038.212-.01.283.07l.68-.263zm-10.297 6.26c-.065.53-.348 1.647-.187 2.332.155.871.823.823 1.069.395.163-.332.2-.711.107-1.069a3.106 3.106 0 00-.984-1.636zm.256.872c.17.262.293.551.364.856a1.3 1.3 0 010 .759c-.086.187-.332.187-.423-.23-.04-.462-.02-.928.06-1.385zm1.727 2.661c-.517.012-.67.472-.47.82.207.31.521.534.882.63a3.106 3.106 0 001.908-.037c-.422-.32-1.25-1.123-1.903-1.342a1.255 1.255 0 00-.417-.07zm.088.401a.807.807 0 01.201.04c.429.197.83.45 1.192.753a2.82 2.82 0 01-.962-.107 1.3 1.3 0 01-.642-.396c-.095-.134-.036-.3.21-.29zm-2.285.183a1.54 1.54 0 00-.984.45 3.106 3.106 0 00-.936 1.673c.535-.203 1.604-.519 2.139-.973.663-.588.251-1.166-.22-1.15zm-.025.341c.188.008.276.217-.04.488a5.39 5.39 0 01-1.234.631c.134-.277.315-.528.534-.743a1.3 1.3 0 01.7-.374.284.284 0 01.04-.002z"/>',
    steelseries: '<path d="M14.08008 0c-1.00234 0-1.8125.80893-1.8125 1.8086v2.57226c-4.01871.7444-7.19505 3.9119-7.93946 7.91992H1.8125c-1.001 0-1.8125.80698-1.8125 1.80664 0 .99833.8115 1.8086 1.8125 1.8086h2.51563C5.18077 20.5094 9.22875 24 14.08008 24 19.54884 24 24 19.56148 24 14.10742c0-4.83662-3.50067-8.87524-8.10742-9.72656V1.80859C15.89258.80893 15.08108 0 14.08008 0ZM4.69336 3.17578c-1.00368 0-1.8164.80955-1.8164 1.81055 0 .99966.81272 1.8125 1.8164 1.8125 1.001 0 1.8164-.81284 1.8164-1.8125 0-1.001-.8154-1.81055-1.8164-1.81055zm9.38672 4.65625c3.46809 0 6.29297 2.81398 6.29297 6.2754 0 3.46006-2.82488 6.27734-6.29297 6.27734-3.46943 0-6.29297-2.81728-6.29297-6.27735 0-3.4614 2.82354-6.27539 6.29297-6.27539zm-.01758 2.4043c-2.14634 0-3.89258 1.73986-3.89258 3.88086S11.91616 18 14.0625 18c2.14634 0 3.89258-1.74182 3.89258-3.88281 0-2.141-1.74624-3.88086-3.89258-3.88086zm0 2.7168c.6455 0 1.16797.51989 1.16797 1.16406 0 .64283-.52246 1.16797-1.16797 1.16797-.64417 0-1.16992-.52514-1.16992-1.16797 0-.64417.52575-1.16407 1.16992-1.16407z"/>',
    nintendo: '<path d="m4.447 12.546-1.202-1.942h-.864v2.793h.864v-1.942l1.202 1.942h.856v-2.793H4.44l.007 1.942Zm6.828-1.001v-.279h-.451v-.376h-.841v.376h-.458v.279h.458v1.852h.841v-1.852h.451Zm-5.491 1.844h.834v-1.852h-.834v1.852Zm0-2.213h.841v-.572h-.841v.572Zm14.663.233c-.676 0-1.224.467-1.224 1.039 0 .572.548 1.039 1.224 1.039.676 0 1.225-.467 1.225-1.039 0-.572-.549-1.039-1.225-1.039Zm.338 1.431c0 .293-.173.414-.338.414-.165 0-.346-.121-.346-.414v-.783c0-.294.173-.414.346-.414.165 0 .338.12.338.414v.783Zm-2.659-1.212a1.093 1.093 0 0 0-.473-.166c-.601-.053-1.067.482-1.067.971 0 .648.496.881.571.919.285.128.646.135.961-.068v.105h.827v-2.785h-.827c.008 0 .008.595.008 1.024Zm.008.828v.331c0 .286-.196.361-.331.361s-.331-.075-.331-.361v-.662c0-.287.196-.362.331-.362.128 0 .33.075.33.362v.331h.001Zm-9.556-1.001a1.02 1.02 0 0 0-.668.278v-.196h-.834v1.852h.834V12.17c0-.158.172-.339.398-.339.225 0 .383.181.383.339v1.219h.834v-1.008c0-.731-.631-.942-.947-.926Zm6.798 0a1.01 1.01 0 0 0-.668.278v-.196h-.834v1.852h.834V12.17c0-.158.173-.339.398-.339.225 0 .383.181.383.339v1.219h.834v-1.008c0-.731-.631-.942-.947-.926Zm-1.75 1.016c0-.572-.556-1.054-1.232-1.054-.683 0-1.232.467-1.232 1.039 0 .572.549 1.039 1.232 1.039.564 0 1.044-.324 1.187-.76h-.834v.112c0 .339-.225.414-.345.414-.128 0-.353-.075-.353-.413v-.385l1.577.008Zm-1.517-.655a.346.346 0 0 1 .293-.166c.112 0 .225.053.293.166.052.09.052.203.052.361h-.698c0-.158.007-.263.06-.361Zm9.893-.866c0-.09-.068-.135-.203-.135h-.188v.474h.113v-.196h.06l.09.196h.128l-.105-.211c.067-.022.105-.068.105-.128Zm-.218.068h-.06v-.136h.052c.068 0 .105.023.105.068 0 .053-.029.068-.097.068Zm.007-.392a.433.433 0 0 0-.428.43c0 .233.196.429.429.429a.429.429 0 0 0 0-.859h-.001Zm0 .776a.35.35 0 0 1-.345-.346.35.35 0 0 1 .346-.347.35.35 0 0 1 .345.347.35.35 0 0 1-.345.346h-.001Zm-.938-2.364H3.132C1.254 9.03 0 10.386 0 12.004s1.254 2.959 3.14 2.959h17.72c1.886 0 3.14-1.34 3.14-2.959-.007-1.618-1.269-2.966-3.147-2.966Zm-.008 5.202H3.14c-1.495.008-2.404-1.001-2.404-2.236 0-1.235.917-2.228 2.404-2.236h17.705c1.487 0 2.404 1.001 2.404 2.236 0 1.235-.909 2.236-2.404 2.236Z"/>',
    xbox: '<path d="M4.102 21.033C6.211 22.881 8.977 24 12 24c3.026 0 5.789-1.119 7.902-2.967 1.877-1.912-4.316-8.709-7.902-11.417-3.582 2.708-9.779 9.505-7.898 11.417zm11.16-14.406c2.5 2.961 7.484 10.313 6.076 12.912C23.002 17.48 24 14.861 24 12.004c0-3.34-1.365-6.362-3.57-8.536 0 0-.027-.022-.082-.042-.063-.022-.152-.045-.281-.045-.592 0-1.985.434-4.805 3.246zM3.654 3.426c-.057.02-.082.041-.086.042C1.365 5.642 0 8.664 0 12.004c0 2.854.998 5.473 2.661 7.533-1.401-2.605 3.579-9.951 6.08-12.91-2.82-2.813-4.216-3.245-4.806-3.245-.131 0-.223.021-.281.046v-.002zM12 3.551S9.055 1.828 6.755 1.746c-.903-.033-1.454.295-1.521.339C7.379.646 9.659 0 11.984 0H12c2.334 0 4.605.646 6.766 2.085-.068-.046-.615-.372-1.52-.339C14.946 1.828 12 3.545 12 3.545v.006z"/>',
    sony: '<path d="M8.984 2.596v17.547l3.915 1.261V6.688c0-.69.304-1.151.794-.991.636.18.76.814.76 1.505v5.875c2.441 1.193 4.362-.002 4.362-3.152 0-3.237-1.126-4.675-4.438-5.827-1.307-.448-3.728-1.186-5.39-1.502zm4.656 16.241l6.296-2.275c.715-.258.826-.625.246-.818-.586-.192-1.637-.139-2.357.123l-4.205 1.5V14.98l.24-.085s1.201-.42 2.913-.615c1.696-.18 3.785.03 5.437.661 1.848.601 2.04 1.472 1.576 2.072-.465.6-1.622 1.036-1.622 1.036l-8.544 3.107V18.86zM1.807 18.6c-1.9-.545-2.214-1.668-1.352-2.32.801-.586 2.16-1.052 2.16-1.052l5.615-2.013v2.313L4.205 17c-.705.271-.825.632-.239.826.586.195 1.637.15 2.343-.12L8.247 17v2.074c-.12.03-.256.044-.39.073-1.939.331-3.996.196-6.038-.479z"/>',
    siberia: '<path d="M3.4 4.2h4.4L12 9.6l4.2-5.4h4.4l-6.2 7.6 6.4 8h-4.5L12 14.4l-4.3 5.4H3.2l6.4-8L3.4 4.2Z"/>',
    mchose: '<path d="M4 19V7.4c0-.62.73-.94 1.16-.5L12 13.2l6.84-6.3c.43-.44 1.16-.12 1.16.5V19h-3.3v-6.6L12 16.6l-4.7-4.2V19H4Z"/>'
  };
  var BRAND_ANY = '<rect x="4" y="4" width="16" height="16" rx="4"/><path d="M9 12h6"/>';
  /* 官方矢量标（Simplified brand marks, Simple Icons / CC0）: ROG eye, logitech G, Razer snake,
     SteelSeries target, Nintendo, Xbox sphere, PlayStation. mchose 无公开矢量，用几何 M 代标。 */
  function brandMark(id, size) {
    var k = BRAND_MARK[id] ? id : 'any';
    var n = size || 14;
    if (k === 'any') {
      return '<svg class="bmark" viewBox="0 0 24 24" width="' + n + '" height="' + n + '" fill="none" ' +
        'stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
        BRAND_ANY + '</svg>';
    }
    return '<svg class="bmark" viewBox="0 0 24 24" width="' + n + '" height="' + n + '" fill="currentColor" aria-hidden="true">' +
      BRAND_MARK[k] + '</svg>';
  }

  var TYPE_LABEL = {
    mouse:    { zh: '鼠标', en: 'Mouse' },
    keyboard: { zh: '键盘', en: 'Keyboard' },
    headset:  { zh: '耳机', en: 'Headset' },
    gamepad:  { zh: '手柄', en: 'Controller' },
    receiver: { zh: '接收器', en: 'Receiver' }
  };

  var I18N = {
    appName:            { zh: '外设电量', en: 'Peripheral Power' },
    brandLine:          { zh: 'ROG POWER · 只读电量', en: 'ROG POWER · read-only battery' },

    /* taskbar / panel */
    taskbar:            { zh: '任务栏电量区', en: 'Taskbar band' },
    panel:              { zh: '电量面板', en: 'Power panel' },
    devices:            { zh: '设备', en: 'Devices' },
    devicesN:           { zh: '{n} 台设备', en: '{n} devices' },
    pinnedN:            { zh: '置顶 {n} 台', en: '{n} kept on top' },
    pinnedHint:         { zh: '点空白处收起 · Esc 关闭', en: 'Click away or press Esc to close' },
    pinHint:            { zh: '点一行 = 放进 / 拿出任务栏', en: 'Click a row to pin or unpin' },
    total:              { zh: '合计', en: 'Total' },
    avg:                { zh: '平均', en: 'Average' },
    hiddenSection:      { zh: '未在任务栏显示', en: 'Not on the taskbar' },
    pinnedSection:      { zh: '任务栏上', en: 'On the taskbar' },
    refresh:            { zh: '立即刷新', en: 'Refresh now' },
    settings:           { zh: '设置', en: 'Settings' },
    detail:             { zh: '设备详情', en: 'Device detail' },
    back:               { zh: '返回', en: 'Back' },
    search:             { zh: '搜索设备', en: 'Search devices' },
    searchEmpty:        { zh: '没有匹配的设备', en: 'No matching device' },
    noDevices:          { zh: '还没有设备', en: 'No devices yet' },
    noDevicesHint:      { zh: '插上 2.4G 接收器或打开蓝牙外设，3 秒内会出现在这里。', en: 'Plug in a 2.4G receiver or power on a Bluetooth device — it shows up within 3 seconds.' },
    allAsleep:          { zh: '全部休眠', en: 'All asleep' },
    allAsleepHint:      { zh: '它们会保留最后一次读数；动一下鼠标就会唤醒。', en: 'Last readings are kept; wiggle a device to wake it.' },
    lastRead:           { zh: '读数时间', en: 'Last read' },
    readingNow:         { zh: '正在读取…', en: 'Reading…' },
    updatedAt:          { zh: '{t} 更新', en: 'Updated {t}' },
    updatedAgo:         { zh: '{n} 分钟前', en: '{n} min ago' },
    stale:              { zh: '{t} 读数 · 已过期', en: 'Read at {t} · stale' },
    skinDots:           { zh: '面板配色', en: 'Panel accent' },

    /* states */
    stOk:               { zh: '正常', en: 'Normal' },
    stLow:              { zh: '电量偏低', en: 'Low battery' },
    stCharging:         { zh: '充电中', en: 'Charging' },
    /* "满电" and not "已充满": 100 % is observable, a finished charge cycle is
       not (docs/charging-detection.md §6.2 red line). Same key, honest copy. */
    stFull:             { zh: '满电', en: 'Full' },
    stAsleep:           { zh: '已休眠', en: 'Asleep' },
    /* The link answered a moment ago and is being rebuilt. The waiting state, so
       the label never carries a percentage of its own. */
    stConnecting:       { zh: '正在连接', en: 'Connecting' },
    /* A USB-powered-only device: online, with no battery to measure. */
    stWired:            { zh: '有线供电', en: 'Wired power' },
    stUnknown:          { zh: '读不到', en: 'Unavailable' },
    stDisconnected:     { zh: '未连接', en: 'Not connected' },
    /* 超过 30 分钟没有任何真实读数：接收器的 FF AA 对「睡了」和「切走了」
       是同一句话，所以按时间给一个诚实的说法，并带上多久以前读到的。 */
    stDisconnectedAgo:  { zh: '未连接 · {m} 分钟前读数', en: 'Not connected · read {m} min ago' },

    /* power · docs/charging-detection.md §6.2
       Six sentences, one per power state, each of them something the app can
       actually observe. There is deliberately no "已充满": "full" is observable,
       "finished charging" is a process no protocol here reports. */
    pwCharging:         { zh: '已通电 · 正在充电', en: 'On power · charging' },
    pwFullOnPower:      { zh: '已通电 · 满电（可能浮充）', en: 'On power · full (may be float-charging)' },
    pwPoweredIdle:      { zh: '已通电 · 未在充电', en: 'On power · not charging' },
    pwUnplugged:        { zh: '已取下 · 未在充电', en: 'Off power · not charging' },
    pwOffline:          { zh: '已离线，无法判断', en: 'Offline, can\'t tell' },
    pwUnknown:          { zh: '无法判断', en: 'Can\'t tell' },

    /* time */
    remainDays:         { zh: '还可用 {d} 天 {h} 小时', en: '{d}d {h}h left' },
    remainHours:        { zh: '还可用 {h} 小时', en: '{h}h left' },
    toFull:             { zh: '约 {m} 分钟充满', en: 'Full in ~{m} min' },
    chargingPct:        { zh: '充电中 {n}%', en: 'Charging {n}%' },
    fullPct:            { zh: '满电 {n}%', en: 'Full {n}%' },
    lastPct:            { zh: '上次 {n}%', en: 'last {n}%' },
    drained:            { zh: '按最近 7 天放电曲线折算', en: 'Estimated from the last 7 days' },

    /* trust */
    trustVerified:      { zh: '真机验证', en: 'Verified' },
    trustDocumented:    { zh: '文档依据', en: 'Documented' },
    trustEstimated:     { zh: '估算', en: 'Estimated' },
    trustUnknown:       { zh: '未适配', en: 'Unadapted' },
    trustHint:          { zh: '数字的可信度：真机验证 > 文档依据 > 估算 > 未适配。', en: 'Confidence: verified > documented > estimated > unadapted.' },

    /* settings shell */
    settingsTitle:      { zh: '设置', en: 'Settings' },
    navDevices:         { zh: '我的设备', en: 'Devices' },
    navLook:            { zh: '外观', en: 'Appearance' },
    navWidget:          { zh: '小组件', en: 'Widgets' },
    navAlert:           { zh: '提醒', en: 'Alerts' },
    navRead:            { zh: '读取', en: 'Reading' },
    navGeneral:         { zh: '通用', en: 'General' },
    navStats:           { zh: '统计', en: 'History' },
    navAbout:           { zh: '关于', en: 'About' },
    resetDefaults:      { zh: '恢复默认', en: 'Reset defaults' },
    saved:              { zh: '已保存', en: 'Saved' },
    on:                 { zh: '开', en: 'On' },
    off:                { zh: '关', en: 'Off' },

    /* devices page */
    devPinned:          { zh: '置顶', en: 'Keep on top' },
    devWidget:          { zh: '固定到小组件', en: 'Pin to widget' },
    surfWidget:         { zh: '小组件', en: 'Widget' },
    devHide:            { zh: '隐藏', en: 'Hide' },
    devRename:          { zh: '改名', en: 'Rename' },
    devForget:          { zh: '移除', en: 'Remove' },
    devDetected:        { zh: '检测到的其他设备', en: 'Other detected devices' },
    devOnline:          { zh: '在线 {n}', en: '{n} online' },
    devAsleep:          { zh: '休眠 {n}', en: '{n} asleep' },
    devOffline:         { zh: '未连接 {n}', en: '{n} offline' },
    nameLimit:          { zh: '最多 32 个字符，只改本机显示名。', en: 'Up to 32 characters, local display name only.' },
    noBatteryCta:       { zh: '读不到电量？', en: 'Can’t read the battery?' },
    adaptNow:           { zh: '适配', en: 'Adapt' },
    noBatterySub:       { zh: '三条路，任选一条，适配后和设备一样显示。', en: 'Three routes. Pick one and it shows up like any other device.' },
    addDevice:          { zh: '添加设备', en: 'Add device' },
    addDeviceHint:      { zh: '插上接收器，或用蓝牙配对，然后点重新扫描。', en: 'Plug in a receiver or pair over Bluetooth, then rescan.' },
    rescan:             { zh: '重新扫描', en: 'Rescan' },
    scanRunning:        { zh: '扫描中… 已发现 {n} 台', en: 'Scanning… {n} found' },

    /* where the two surfaces show */
    shownIn:            { zh: '显示在哪', en: 'Shown in' },
    surfBoth:           { zh: '任务栏 + 托盘', en: 'Taskbar and tray' },
    surfTaskbar:        { zh: '只看任务栏', en: 'Taskbar only' },
    surfTray:           { zh: '只看托盘', en: 'Tray only' },
    trayGlyphLabel:     { zh: '托盘图标标出类型', en: 'Type badge on the tray icon' },
    chipDevices:        { zh: '任务栏显示哪些', en: 'Devices on the taskbar' },
    trayDevices:        { zh: '托盘显示哪些', en: 'Devices in the tray' },
    taskbarPos:         { zh: '任务栏位置', en: 'Taskbar position' },
    sideLeft:           { zh: '任务栏左侧 · 全部设备', en: 'Left of the taskbar · every device' },
    sideRight:          { zh: '任务栏右侧 · 4 台 + N', en: 'Right of the taskbar · 4 + N' },
    alignLabel:         { zh: '内容对齐', en: 'Alignment' },
    alignLeft:          { zh: '左对齐', en: 'Left' },
    alignCenter:        { zh: '居中', en: 'Center' },
    alignRight:         { zh: '右对齐', en: 'Right' },
    showPinned:         { zh: '只显示已固定', en: 'Show pinned only' },
    showAllDevices:     { zh: '显示全部设备', en: 'Show every device' },

    /* appearance page */
    lookTray:           { zh: '任务栏形态', en: 'Taskbar form' },
    formChip:           { zh: '图标 + 数字', en: 'Icon + number' },
    formCapsule:        { zh: '胶囊条', en: 'Capsule' },
    formRing:           { zh: '数字环', en: 'Number ring' },
    formDial:           { zh: '刻度表盘', en: 'Dial' },
    lookPanel:          { zh: '面板配色', en: 'Panel accent' },
    lookSkin:           { zh: '皮肤', en: 'Skin' },
    skinHint:           { zh: '五套皮肤功能完全一致，只换表现层。点另一套会在新标签打开它自己的完整应用。', en: 'All five skins share every feature; only the surface changes. Another skin opens its own full app in a new tab.' },
    lookDual:           { zh: '每块显示器都显示', en: 'Show on every display' },
    lookDisplay:        { zh: '显示器', en: 'Display' },
    dispPrimary:        { zh: '主显示器', en: 'Main display' },
    dispSecondary:      { zh: '副显示器', en: 'Secondary display' },
    dispAll:            { zh: '全部显示器', en: 'All displays' },
    lookFollow:         { zh: '跟随系统明暗', en: 'Follow system theme' },
    lookTransition:     { zh: '换肤过渡', en: 'Skin transition' },
    msTransition:       { zh: '220ms · 淡入', en: '220ms · fade' },

    /* widgets page */
    wForm:              { zh: '小组件形态', en: 'Widget form' },
    wMulti:             { zh: '多设备', en: 'Multi-device' },
    wRing:              { zh: '环形刻度', en: 'Ring dial' },
    wSquircle:          { zh: '柔角方块', en: 'Squircle' },
    wCapsule:           { zh: '横向胶囊', en: 'Wide capsule' },
    wBattery:           { zh: '经典电池', en: 'Classic battery' },
    wDigits:            { zh: '轻盈数字', en: 'Light digits' },
    wSize:              { zh: '尺寸', en: 'Size' },
    sizeS:              { zh: '小', en: 'Small' },
    sizeM:              { zh: '中', en: 'Medium' },
    sizeL:              { zh: '大', en: 'Large' },
   wLock:              { zh: '锁定位置', en: 'Lock position' },
    wTopmost:           { zh: '始终置顶', en: 'Always on top' },
   wClick:             { zh: '鼠标点穿', en: 'Click-through' },
    wAnim:              { zh: '充电时播放动效', en: 'Charging animation' },
    wOpacity:           { zh: '组件不透明度', en: 'Widget opacity' },
    wDesktopOnly:       { zh: '只显示在桌面层，不盖窗口、不进 Alt+Tab。', en: 'Desktop layer only — never covers windows, never in Alt+Tab.' },
    wPreview:           { zh: '实时预览', en: 'Live preview' },
    wDragHint:          { zh: '拖到桌面任意位置，松手吸附 8px。', en: 'Drag anywhere; it snaps within 8px.' },
    wShow:              { zh: '在桌面显示小组件', en: 'Show the widget on the desktop' },
    wShowHint:          { zh: '关掉后位置会记住，下次打开还在原处。', en: 'Turning it off keeps the position for next time.' },
    wNoPin:             { zh: '还没有固定设备，先在面板里固定一台。', en: 'Nothing pinned yet — pin a device in the panel.' },
    wGrip:              { zh: '拖这个角可以移动（点穿时唯一能按住的地方）', en: 'Drag this corner to move it — the only spot that works with click-through on' },

    /* alerts page */
    alertEnable:        { zh: '低电量提醒', en: 'Low battery alert' },
    alertThreshold:     { zh: '提醒阈值', en: 'Threshold' },
    alertFull:          { zh: '充满时也提醒', en: 'Also alert when full' },
    alertOnce:          { zh: '低电量和充满提醒，同一台设备 6 小时内只提醒一次。充电提醒每次充电只响一次。', en: 'Low and full alerts: once per device per 6 hours. The charge alert fires once per charge session.' },
    alertDnd:           { zh: '免打扰时段', en: 'Quiet hours' },
    alertDndHint:       { zh: '只静音通知，不改界面颜色。', en: 'Mutes notifications only — the UI still shows the state.' },
    alertGame:          { zh: '全屏游戏 / 演示时延后', en: 'Defer during fullscreen games' },
    alertGameHint:      { zh: '不弹、不刷新，退出全屏后补一次。', en: 'Nothing pops or refreshes; one catch-up after you exit.' },
    alertTest:          { zh: '发一条测试通知', en: 'Send a test notification' },
    from:               { zh: '从', en: 'From' },
    to:                 { zh: '到', en: 'to' },

    /* reading page */
    readInterval:       { zh: '刷新间隔', en: 'Refresh interval' },
    readBoost:          { zh: '充电时加快到 1 分钟', en: 'Read every minute while charging' },
    readSleep:          { zh: '休眠设备自动降频', en: 'Back off on sleeping devices' },
    readReadOnly:       { zh: '只读模式（强制）', en: 'Read-only mode (enforced)' },
    readReadOnlyHint:   { zh: '只发读电量命令，不改灯效 / DPI / 回报率 / 固件。', en: 'Battery queries only. No lighting, DPI, polling-rate or firmware writes.' },
    readNow:            { zh: '立即读取一次', en: 'Read once now' },
    readLast:           { zh: '上次读取 {t} · {ms}ms', en: 'Last read {t} · {ms}ms' },
    readFail:           { zh: '{n} 台读不到，原因：厂商软件独占了句柄。', en: '{n} devices unreadable — vendor software holds the handle.' },
    readFailCta:        { zh: '打开排障', en: 'Open troubleshooting' },
    readProviders:      { zh: '读取器', en: 'Providers' },
    providerRow:        { zh: '{name} · {n} 台', en: '{name} · {n}' },

    /* general */
    genLang:            { zh: '语言', en: 'Language' },
    langFollow:         { zh: '跟随系统', en: 'System' },
    langZh:             { zh: '中文', en: '中文' },
    langEn:             { zh: 'English', en: 'English' },
    genAutostart:       { zh: '开机自启', en: 'Start with Windows' },
    genStartMin:        { zh: '启动后最小化到托盘', en: 'Start minimized to tray' },
    genSingle:          { zh: '单实例', en: 'Single instance' },
    genSingleHint:      { zh: '再次启动会唤出已有面板，不会有第二个进程。', en: 'Launching again raises the existing panel — never a second process.' },
    genCtrlK:           { zh: 'Ctrl+K 快速搜索', en: 'Ctrl+K quick search' },
    genReduce:          { zh: '减少动效', en: 'Reduce motion' },
    genExport:          { zh: '导出诊断信息', en: 'Export diagnostics' },
    genExportHint:      { zh: '不含序列号、不含设备地址、不含任何联网信息。', en: 'No serial numbers, no device addresses, nothing networked.' },
    genCopy:            { zh: '复制', en: 'Copy' },
    genCopied:          { zh: '已复制', en: 'Copied' },

    /* stats */
    statsRange:         { zh: '范围', en: 'Range' },
    days7:              { zh: '7 天', en: '7 days' },
    days14:             { zh: '14 天', en: '14 days' },
    statsDrain:         { zh: '日均耗电', en: 'Daily drain' },
    statsLeft:          { zh: '按当前速率还能用', en: 'At current rate' },
    statsPeak:          { zh: '最常用', en: 'Most used' },
    statsCurve:         { zh: '电量曲线', en: 'Battery curve' },
    statsEmpty:         { zh: '还没有足够数据', en: 'Not enough data yet' },
    statsEmptyHint:     { zh: '读数满 24 小时后开始画曲线。', en: 'The curve starts after 24 hours of readings.' },
    statsPerDay:        { zh: '{n}% / 天', en: '{n}% / day' },
    statsPct:           { zh: '{n}%', en: '{n}%' },

    /* about */
    aboutVersion:       { zh: '版本', en: 'Version' },
    aboutBuild:         { zh: '1.0.0 · 2026-12-09', en: '1.0.0 · 2026-12-09' },
    aboutCheck:         { zh: '检查更新', en: 'Check for updates' },
    aboutChecking:      { zh: '检查中…', en: 'Checking…' },
    aboutUpToDate:      { zh: '已是最新版本', en: 'You are up to date' },
    aboutSize:          { zh: '体积', en: 'Size' },
    aboutSizeVal:       { zh: '1.2 MB · 单 exe', en: '1.2 MB · single exe' },
    aboutMem:           { zh: '常驻内存', en: 'Resident memory' },
    aboutMemVal:        { zh: '11 MB（实测）', en: '11 MB (measured)' },
    aboutCpu:           { zh: '空闲 CPU', en: 'Idle CPU' },
    aboutCpuVal:        { zh: '0.0 – 0.1%', en: '0.0 – 0.1%' },
    aboutNet:           { zh: '后台网络', en: 'Background network' },
    aboutNetVal:        { zh: '0 次请求', en: 'zero requests' },
    promiseTitle:       { zh: '只读承诺', en: 'Read-only promise' },
    promiseBody:        { zh: '本程序只发送"读电量"命令。不改灯效，不改 DPI，不改回报率，不写固件，不改任何设备设置。', en: 'This app sends battery queries only. No lighting, DPI, polling-rate, firmware or device-setting writes.' },
    promiseAudit:       { zh: '本月 0 次写入设备设置', en: '0 device-setting writes this month' },
    privacyTitle:       { zh: '隐私', en: 'Privacy' },
    privacyBody:        { zh: '零遥测。账单里不会出现这个程序的流量。日志只在本机，导出前可逐条查看。', en: 'Zero telemetry. No traffic ever leaves this machine. Logs stay local and are reviewable before export.' },
    privacyNoNet:       { zh: '后台联网', en: 'Background network' },
    thanks:             { zh: '协议与实现参考', en: 'Protocol references' },
    aboutRefs:          { zh: 'VOV 自有协议实现', en: 'Original VOV protocol implementation' },
    logTitle:           { zh: '最近日志', en: 'Recent log' },
    logEmpty:           { zh: '还没有日志', en: 'No log entries yet' },
    logExport:          { zh: '导出日志', en: 'Export log' },

    /* wizard */
    wizTitle:           { zh: '读不到电量？手动适配', en: 'Can’t read it? Manual adaptation' },
    wizSub:             { zh: '三条路任选一条，适配后和设备一样显示。做到哪一步都会记住。', en: 'Pick one route. It shows up like any other device afterwards. Every step is remembered.' },
    wizStep1:           { zh: '选设备', en: 'Choose device' },
    wizStep2:           { zh: '选方式', en: 'Choose route' },
    wizStep3:           { zh: '验证读数', en: 'Verify' },
    wizPathEstimate:    { zh: '按续航估算', en: 'Estimate from runtime' },
    wizPathEstimateSub: { zh: '1 分钟 · 不用装软件', en: '1 minute · nothing to install' },
    wizPathCapture:     { zh: '自己抓包适配', en: 'Capture it yourself' },
    wizPathCaptureSub:  { zh: '约 15 分钟 · 真实电量 · 推荐', en: '~15 minutes · real reading · recommended' },
    wizPathAi:          { zh: '让 AI 带我', en: 'Let an AI drive' },
    wizPathAiSub:       { zh: 'AI skill · Claude / ChatGPT 都能用', en: 'AI skill · works with Claude / ChatGPT' },
    wizRecommended:     { zh: '推荐', en: 'Recommended' },
    wizNext:            { zh: '下一步', en: 'Next' },
    wizPrev:            { zh: '上一步', en: 'Back' },
    wizFinish:          { zh: '完成', en: 'Finish' },
    wizCancel:          { zh: '稍后再做', en: 'Later' },
    wizSaved:           { zh: '已保存：第 {n} 步 · {p}', en: 'Saved: step {n} · {p}' },
    wizPick:            { zh: '选择要适配的设备', en: 'Pick the device to adapt' },
    wizEstimateBody:    { zh: '用它跑到自动关机，记下小时数；下次接上时把小时数填进来，给出估算电量。', en: 'Run it to shutdown, note the hours, then enter them next time — you get an estimated percentage.' },
    wizHours:           { zh: '实测续航（小时）', en: 'Measured runtime (hours)' },
    wizCaptureBody:     { zh: '1) 打开厂商软件并记下电量 2) 用 HID 工具抓一次报文 3) 把报文贴进来，我们按同一格式读取。', en: '1) Note the vendor app’s percentage 2) Capture one report with a HID tool 3) Paste it here — we read it the same way.' },
    wizAiBody:          { zh: '把下面的提示词交给 AI，它会带你完成抓包并生成一个读取器文件。', en: 'Hand the prompt below to an AI; it walks you through capture and produces a provider file.' },
    wizVerify:          { zh: '适配结果', en: 'Adaptation result' },
    wizVerifyOk:        { zh: '读到 84% · 可信度：估算', en: 'Read 84% · confidence: estimated' },
    wizVerifyFail:      { zh: '还没读到 · 可以换一条路再试', en: 'Nothing yet — try another route' },
    wizCopyPrompt:      { zh: '复制提示词', en: 'Copy prompt' },
    wizDone:            { zh: '这就算适配好了？', en: 'Is that enough?' },
    wizDoneBody:        { zh: '够用了：设备会带着"估算"小标出现在列表里，不会冒充实测。', en: 'Enough: it appears with an “estimated” badge — never disguised as a real reading.' },

    /* notifications: plain sentences, no emoji, the device name and the level in the sentence */
    notifLow:           { zh: '{name} 电量 {n}%，该充电了', en: '{name} is at {n}% - time to charge' },
    notifLowBody:       { zh: '插上充电线。', en: 'Plug it in.' },
    notifFull:          { zh: '{name} 电量 {n}%，已充满', en: '{name} is at {n}% - fully charged' },
    notifFullBody:      { zh: '可以拔掉充电线。', en: 'You can unplug it.' },
    notifCharge:        { zh: '{name} 已开始充电', en: '{name} started charging' },
    notifChargeBody:    { zh: '当前电量 {n}%。', en: 'Now at {n}%.' },
    notifTest:          { zh: '这是一条测试通知', en: 'This is a test notification' },
    notifTestBody:      { zh: '位置、字号、时长都按真实提醒来。', en: 'Same position, size and duration as a real alert.' },
    notifDeferred:      { zh: '全屏时收到 {n} 条，已延后', en: '{n} alerts deferred while fullscreen' },
    notifDnd:           { zh: '免打扰时段内，已静音', en: 'Muted by quiet hours' },
    dismiss:            { zh: '知道了', en: 'Got it' },

    /* context menu */
    ctxRefresh:         { zh: '立即刷新', en: 'Refresh now' },
    ctxAutostart:       { zh: '开机自启', en: 'Start with Windows' },
    ctxPinnedOnly:      { zh: '只显示已固定', en: 'Show pinned only' },
    ctxSettings:        { zh: '设置…', en: 'Settings…' },
    ctxWizard:          { zh: '适配新设备…', en: 'Adapt a new device…' },
    ctxQuit:            { zh: '退出', en: 'Quit' },
    ctxPanel:           { zh: '面板', en: 'Panel' },
    ctxMenu:            { zh: '右键菜单', en: 'Context menu' },

    /* misc */
    now:                { zh: '刚刚', en: 'just now' },
    minuteAgo:          { zh: '{n} 分钟前', en: '{n} min ago' },
    hourAgo:            { zh: '{n} 小时前', en: '{n} h ago' },
    dayAgo:             { zh: '{n} 天前', en: '{n} d ago' },
    close:              { zh: '关闭', en: 'Close' },
    more:               { zh: '还有 {n} 台', en: '+{n} more' },
    devCount:           { zh: '{a} / {b}', en: '{a} / {b}' },
    demoTitle:          { zh: '演示：切换状态', en: 'Demo: switch state' },
    demoHint:           { zh: '这是演示控件，真机上由设备上报决定。', en: 'A demo control — on a real machine the device reports this.' },
    keyboardHint:       { zh: '↑↓ 选择 · Enter 固定 · Ctrl+K 搜索 · Esc 关闭', en: '↑↓ move · Enter pin · Ctrl+K search · Esc close' },
    wallLabel:          { zh: '桌面层 · 不压窗口', en: 'desktop layer · never covers windows' },
    widgetFilter:       { zh: '组件显示范围', en: 'Widget scope' },
    filterAll:          { zh: '全部设备', en: 'All devices' },
    filterFeatured:     { zh: '只看精选', en: 'Featured only' },
    ringStyle:          { zh: '电量环样式', en: 'Ring style' },
    ringContinuous:     { zh: '连续弧', en: 'Continuous' },
    ringSegmented:      { zh: '三段弧', en: '3-segment' },
    displayMode:        { zh: '显示方式', en: 'Display mode' },
   dispCard:           { zh: '卡片窗', en: 'Card window' },
   dispTaskbar:        { zh: '任务栏', en: 'Taskbar' },
   dispRight:          { zh: '屏幕右侧', en: 'Right side' },
   miniBar:            { zh: '迷你条', en: 'Mini bar' },
    miniBarHint:        { zh: '任务栏旁 120×8 的细条，悬停才展开', en: 'A 120×8 strip beside the taskbar, expands on hover' },
    petWidget:          { zh: '角色组件', en: 'Character widget' },
  pairedName:         { zh: '显示已配对主机', en: 'Paired host name' },
  pet:                { zh: '桌面宠物', en: 'Desktop pet' },
    petNone:            { zh: '不显示', en: 'Off' },
    petHint:            { zh: '按电量换表情，低于 20% 会趴下', en: 'Changes face with battery; lies down below 20%' },
    petImport:          { zh: '导入自己的图', en: 'Import your own' },
    petClear:           { zh: '移除图片', en: 'Remove image' },
    petImageOn:         { zh: '已使用自定义图', en: 'Custom image in use' },
    pairedHost:         { zh: '已配对', en: 'Paired with' },
    readOnlyBadge:      { zh: '只读', en: 'READ-ONLY' },
    skinVoid:           { zh: '01 VOID', en: '01 VOID' },
    skinAurora:         { zh: '02 AURORA', en: '02 AURORA' },
    skinPhosphor:       { zh: '06 PHOSPHOR', en: '06 PHOSPHOR' },
    skinMonolith:       { zh: '08 MONOLITH', en: '08 MONOLITH' },
    skinPorcelain:      { zh: '09 PORCELAIN', en: '09 PORCELAIN' },
    skinNebula:         { zh: '10 NEBULA', en: '10 NEBULA' },

    /* wizard + tray copy · restored from app/data/i18n.json (HEAD) because
       app/ui/settings-*.js already resolves these keys and RP.t throws on a
       missing one. core.js is the source of truth for i18n, so they belong here;
       until now they existed only in the generated file. */
    wizScanFound:       { zh: '检测到 {n} 台可读设备', en: 'Found {n} readable devices' },
    wizScanNone:        { zh: '没有检测到可读设备', en: 'No readable device found' },
    wizScanFail:        { zh: '扫描失败：{reason}', en: 'Scan failed: {reason}' },
    wizProto:           { zh: '协议', en: 'Protocol' },
    wizDetected:        { zh: '检测到的硬件', en: 'Detected hardware' },
    wizHoursRange:      { zh: '请输入 1–200 小时', en: 'Enter 1–200 hours' },
    wizCaptureEmpty:    { zh: '先粘贴一段报文', en: 'Paste a report first' },
    wizCaptureFail:     { zh: '解析失败：{reason}', en: 'Could not parse: {reason}' },
    wizRealRead:        { zh: '真机读到 {pct}%', en: 'Read {pct}% from the device' },
    wizApplied:         { zh: '已写入设备表', en: 'Saved to the device table' },
    wizTrust:           { zh: '可信度：{t}', en: 'Trust: {t}' },
    quitApp:            { zh: '退出 VOV', en: 'Quit VOV' }
  };

  var state = {
    devices: [],
    prefs: {},
    wizard: { deviceId: null, step: 1, path: null, hours: 6, done: false, updatedAt: 0 },
    log: [],
    lastRead: Date.now(),
    lastReadMs: 41,
    notifs: [],
    subs: [],
    petImage: '',
    petName: ''
  };

  function clone(o) { return JSON.parse(JSON.stringify(o)); }
  function readLS(k, fb) {
    try {
      var raw = global.localStorage && global.localStorage.getItem(k);
      if (!raw) return clone(fb);
      var v = JSON.parse(raw);
      return v;
    } catch (e) { return clone(fb); }
  }
  function writeLS(k, v) {
    try { global.localStorage && global.localStorage.setItem(k, JSON.stringify(v)); } catch (e) {}
  }

  /* ---------- state helpers ---------- */
  function stateOf(d) {
    if (!d) return 'unknown';
    if (d.asleep) return 'asleep';
    if (d.battery == null) return 'unknown';
    if (d.charging) return d.battery >= 100 ? 'full' : 'charging';
    if (d.battery >= 100) return 'full';
    if (d.battery <= (state.prefs.threshold || 20)) return 'low';
    return 'ok';
  }

  function stateKey(d) {
    return { ok: 'stOk', low: 'stLow', charging: 'stCharging', full: 'stFull', asleep: 'stAsleep', unknown: 'stUnknown' }[stateOf(d)];
  }

  function nameOf(d) {
    if (!d) return '';
    var n = d.name;
    if (n && typeof n === 'object') return n[state.prefs.lang] || n.zh || n.en;
    return String(n || '');
  }

  function brandOf(d) {
    return BRANDS[d && d.brand] || BRANDS.unknown;
  }

  function byId(id) {
    for (var i = 0; i < state.devices.length; i++) if (state.devices[i].id === id) return state.devices[i];
    return null;
  }

  function pinned() {
    return state.devices.filter(function (d) { return d.pinned && !d.hidden; });
  }
  function loose() {
    return state.devices.filter(function (d) { return !d.pinned && !d.hidden; });
  }
  function visible() {
    return state.devices.filter(function (d) { return !d.hidden; });
  }

  function remaining(d) {
    if (!d || d.battery == null || d.asleep) return null;
    var rate = d.drain || 2;
    if (d.charging) {
      var toFull = Math.max(0, Math.round((100 - d.battery) / 12 * 60));
      return { charging: true, minutes: toFull };
    }
    var mins = Math.round(d.battery / rate * 60);
    return { charging: false, minutes: mins };
  }

  function remainText(d) {
    var r = remaining(d);
    if (!r) return '';
    if (r.charging) return t('toFull', { m: r.minutes });
    var days = Math.floor(r.minutes / 1440);
    var hours = Math.floor((r.minutes % 1440) / 60);
    if (days >= 1) return t('remainDays', { d: days, h: hours });
    return t('remainHours', { h: Math.max(1, hours) });
  }

  /* deterministic 14-day history per device */
  function history(d, days) {
    days = days || 14;
    var out = [];
    var seed = 0;
    var s = String(d.id);
    for (var i = 0; i < s.length; i++) seed = (seed * 31 + s.charCodeAt(i)) % 9973;
    var cur = d.battery == null ? 60 : d.battery;
    for (var day = days - 1; day >= 0; day--) {
      seed = (seed * 1103515245 + 12345) % 2147483648;
      var wobble = ((seed / 2147483648) * 26) - 13;
      cur = Math.max(3, Math.min(100, (d.battery == null ? 62 : d.battery) + wobble - day * 0.6));
      if (d.charging && day === days - 1) cur = Math.min(100, d.battery + 6);
      out.push({ day: day, value: Math.round(cur) });
    }
    return out;
  }

  /* ---------- i18n ---------- */
  function lang() { return state.prefs.lang === 'en' ? 'en' : 'zh'; }

  function t(key, vars) {
    var e = I18N[key];
    var str = e ? (e[lang()] || e.zh || key) : key;
    if (vars) {
      Object.keys(vars).forEach(function (k) {
        str = str.replace(new RegExp('\\{' + k + '\\}', 'g'), String(vars[k]));
      });
    }
    return str;
  }

  /* ---------- time ---------- */
  function pad(n) { return (n < 10 ? '0' : '') + n; }
  function time(ts) {
    var d = new Date(ts || Date.now());
    return pad(d.getHours()) + ':' + pad(d.getMinutes());
  }
  function agoText(ts) {
    var m = Math.max(0, Math.round((Date.now() - ts) / 60000));
    if (m < 1) return t('now');
    if (m < 60) return t('minuteAgo', { n: m });
    var h = Math.floor(m / 60);
    if (h < 24) return t('hourAgo', { n: h });
    return t('dayAgo', { n: Math.floor(h / 24) });
  }

  /* ---------- events ---------- */
  function on(fn) {
    if (typeof fn === 'function') state.subs.push(fn);
    return function () {
      state.subs = state.subs.filter(function (f) { return f !== fn; });
    };
  }
  function emit(reason) {
    state.subs.forEach(function (fn) {
      try { fn(reason || 'update'); } catch (e) { if (global.console) console.warn('RP subscriber failed', e); }
    });
  }

  /* ---------- prefs ---------- */
  function getPref(k) { return state.prefs[k]; }
  function setPref(k, v) {
    state.prefs[k] = v;
    writeLS(K.prefs, state.prefs);
    if (k === 'lang') { /* skins re-render on the same emit */ }
    emit('pref:' + k);
  }
  function resetPrefs() {
    state.prefs = clone(DEFAULT_PREFS);
    state.prefs.skin = (document.body && document.body.getAttribute('data-skin')) || 'void';
    writeLS(K.prefs, state.prefs);
    emit('reset');
  }
  function setLang(l) { setPref('lang', l === 'en' ? 'en' : 'zh'); }

  /* ---------- devices ---------- */
  function pin(id, on_) {
    var d = byId(id); if (!d) return;
    d.pinned = !!on_;
    if (d.pinned && pinned().length > 6) {
      var extra = pinned().filter(function (x) { return x.id !== id; });
      var last = extra[extra.length - 1];
      if (last) last.pinned = false;
    }
    writeLS(K.devs, state.devices);
    addLog('pin', d.pinned ? '固定 ' + nameOf(d) : '取消固定 ' + nameOf(d),
      d.pinned ? 'Pinned ' + nameOf(d) : 'Unpinned ' + nameOf(d));
    emit('pin');
  }
  function rename(id, name) {
    var d = byId(id); if (!d) return;
    name = String(name || '').slice(0, 32).trim();
    if (!name) return;
    d.name = { zh: name, en: name };
    writeLS(K.devs, state.devices);
    addLog('rename', '改名：' + name, 'Renamed: ' + name);
    emit('name');
  }
  function hide(id, on_) {
    var d = byId(id); if (!d) return;
    d.hidden = !!on_;
    if (d.hidden && d.pinned) d.pinned = false;
    writeLS(K.devs, state.devs || state.devices);
    emit('hide');
  }
  function forget(id) {
    state.devices = state.devices.filter(function (d) { return d.id !== id; });
    writeLS(K.devs, state.devices);
    emit('forget');
  }
  function setDev(id, patch) {
    var d = byId(id); if (!d) return;
    Object.keys(patch).forEach(function (k) { d[k] = patch[k]; });
    writeLS(K.devs, state.devices);
    emit('dev');
  }

  function refresh() {
    var n = 0;
    state.devices.forEach(function (d) {
      if (d.asleep || d.battery == null) return;
      n++;
      var delta = d.charging ? 1 : (Math.random() < 0.34 ? -1 : 0);
      d.battery = Math.max(0, Math.min(100, d.battery + delta));
      d.seen = 0;
    });
    state.lastRead = Date.now();
    state.lastReadMs = 28 + Math.round(Math.random() * 60);
    addLog('read', '刷新 ' + n + ' 台 · ' + state.lastReadMs + 'ms', 'Refreshed ' + n + ' · ' + state.lastReadMs + 'ms');
    writeLS(K.devs, state.devices);
    emit('refresh');
  }

  /* ---------- notifications ---------- */
  function inDnd() {
    if (!state.prefs.dndEnabled) return false;
    function toMin(s) { var p = String(s || '00:00').split(':'); return (+p[0]) * 60 + (+p[1] || 0); }
    var now = new Date();
    var m = now.getHours() * 60 + now.getMinutes();
    var a = toMin(state.prefs.dndFrom), b = toMin(state.prefs.dndTo);
    return a <= b ? (m >= a && m < b) : (m >= a || m < b);
  }

  function notify(kind, dev, extra) {
    var title, body;
    if (kind === 'low') {
      title = t('notifLow', { name: dev ? nameOf(dev) : '', n: dev ? dev.battery : '' });
      body = t('notifLowBody');
    } else if (kind === 'full') {
      title = t('notifFull', { name: dev ? nameOf(dev) : '' });
      body = t('notifFullBody');
    } else {
      title = t('notifTest');
      body = t('notifTestBody');
    }
    var muted = inDnd();
    var item = { id: 'n' + Date.now() + Math.random().toString(16).slice(2, 6), kind: kind, title: title, body: body, t: Date.now(), muted: muted, dev: dev ? dev.id : null };
    state.notifs.unshift(item);
    if (state.notifs.length > 8) state.notifs.pop();
    addLog('notify', '通知：' + title, 'Notice: ' + title);
    emit('notify');
    return { item: item, muted: muted };
  }

  /* ---------- wizard ---------- */
  function wizardSet(patch) {
    Object.keys(patch).forEach(function (k) { state.wizard[k] = patch[k]; });
    state.wizard.updatedAt = Date.now();
    writeLS(K.wiz, state.wizard);
    emit('wizard');
  }
  function wizardReset() {
    state.wizard = { deviceId: null, step: 1, path: null, hours: 6, done: false, updatedAt: 0 };
    writeLS(K.wiz, state.wizard);
    emit('wizard');
  }
  function wizardNext() { wizardSet({ step: Math.min(3, (state.wizard.step || 1) + 1) }); }
  function wizardBack() { wizardSet({ step: Math.max(1, (state.wizard.step || 1) - 1) }); }

  /* ---------- log ---------- */
  function addLog(kind, zh, en) {
    state.log.unshift({ t: Date.now(), kind: kind, zh: zh, en: en });
    if (state.log.length > 200) state.log.pop();
    writeLS(K.log, state.log);
  }
  function logText() {
    return state.log.map(function (l) {
      return time(l.t) + '  ' + (lang() === 'en' ? l.en : l.zh);
    }).join('\n');
  }
  function exportLog() {
    var head = 'ROG POWER · ' + t('logTitle') + ' · ' + new Date().toISOString() + '\n';
    try {
      var blob = new Blob([head + logText()], { type: 'text/plain;charset=utf-8' });
      var a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      a.download = 'rog-power-log.txt';
      document.body.appendChild(a); a.click(); a.remove();
      setTimeout(function () { URL.revokeObjectURL(a.href); }, 2000);
      return true;
    } catch (e) { return false; }
  }
  function diagText() {
    var lines = [];
    lines.push('ROG POWER v1.0.0 · diagnostics');
    lines.push('time: ' + new Date().toISOString());
    lines.push('devices: ' + visible().length + ' (pinned ' + pinned().length + ')');
    lines.push('refresh: ' + state.prefs.refreshMin + ' min; threshold: ' + state.prefs.threshold + '%');
    lines.push('read-only: true; telemetry: none; serials: omitted; addresses: omitted');
    visible().forEach(function (d) {
      lines.push('- ' + d.brand + ' / ' + d.type + ' / ' + (d.battery == null ? 'n/a' : d.battery + '%') +
        ' / ' + stateOf(d) + ' / trust=' + d.trust + ' / provider=' + d.provider);
    });
    return lines.join('\n');
  }

  /* ---------- misc ---------- */
  function reset() {
    state.devices = clone(DEFAULT_DEVICES);
    state.prefs = clone(DEFAULT_PREFS);
    state.prefs.skin = (document.body && document.body.getAttribute('data-skin')) || 'void';
    state.wizard = { deviceId: null, step: 1, path: null, hours: 6, done: false, updatedAt: 0 };
    state.log = [];
    state.lastRead = Date.now();
    writeLS(K.devs, state.devices);
    writeLS(K.prefs, state.prefs);
    writeLS(K.wiz, state.wizard);
    writeLS(K.log, state.log);
    emit('reset');
  }

  function fmtPct(d) {
    if (!d || d.battery == null) return '—';
    return String(Math.round(d.battery));
  }

  function escape(s) {
    return String(s == null ? '' : s).replace(/[&<>"']/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c];
    });
  }

  function init() {
    state.devices = readLS(K.devs, DEFAULT_DEVICES);
    if (!state.devices.some(function (d) { return d.id === 'd12'; })) {
      var t7 = DEFAULT_DEVICES.filter(function (d) { return d.id === 'd12'; })[0];
      if (t7) state.devices.push(clone(t7));
    }
    /* make sure new default devices arrive for existing storage */
    DEFAULT_DEVICES.forEach(function (dd) {
      if (!state.devices.some(function (x) { return x.id === dd.id; })) state.devices.push(clone(dd));
    });
    state.prefs = Object.assign(clone(DEFAULT_PREFS), readLS(K.prefs, {}));
    state.wizard = Object.assign({ deviceId: null, step: 1, path: null, hours: 6, done: false, updatedAt: 0 }, readLS(K.wiz, {}));
    state.log = readLS(K.log, []);
    var pet = readLS(K.pet, { image: '', name: '' });
    state.petImage = pet.image || '';
    state.petName = pet.name || '';
    state.lastRead = Date.now() - 2 * 60000;
    if (typeof global.matchMedia === 'function') {
      try {
        var mq = global.matchMedia('(prefers-reduced-motion: reduce)');
        if (mq && mq.matches) state.prefs.reduceMotion = true;
      } catch (e) {}
    }
  }

  init();

  global.RP = {
    /* data */
    get devices() { return state.devices; },
    get prefs() { return state.prefs; },
    get wizard() { return state.wizard; },
    get log() { return state.log; },
    get notifs() { return state.notifs; },
    get lastRead() { return state.lastRead; },
    get lastReadMs() { return state.lastReadMs; },
    BRANDS: BRANDS,
    TYPE_LABEL: TYPE_LABEL,
    brandMark: brandMark,
    subscribe: on,
    setBattery: function (id, v) {
      var n = (v == null || isNaN(v)) ? null : Math.max(0, Math.min(100, Math.round(v)));
      setDev(id, { battery: n, seen: 0 });
      return n;
    },
    SKINS: [
      { id: 'void', file: '01-void.html', key: 'skinVoid' },
      { id: 'aurora', file: '02-aurora.html', key: 'skinAurora' },
      { id: 'porcelain', file: '09-porcelain.html', key: 'skinPorcelain' }
    ],

    /* character widget */
    PETS: PETS,
    petOf: function () { var p = state.prefs.pet; for (var i = 0; i < PETS.length; i++) if (PETS[i].id === p) return PETS[i]; return null; },
    setPet: function (id) {
      var ok = id === 'none' || PETS.some(function (p) { return p.id === id; });
      setPref('pet', ok ? id : 'none');
    },
    petImage: function () { return state.petImage || ''; },
    petName: function () { return state.petName || ''; },
    setPetImage: function (dataUrl, name) {
      state.petImage = String(dataUrl || '');
      state.petName = String(name || '');
      try { writeLS(K.pet, { image: state.petImage, name: state.petName }); } catch (e) {}
      emit('pet:image');
    },
    clearPetImage: function () {
      state.petImage = ''; state.petName = '';
      try { writeLS(K.pet, { image: '', name: '' }); } catch (e) {}
      emit('pet:image');
    },
    hostOf: function (d) {
      if (!d || !state.prefs.pairedName || !d.host) return '';
      return (t('pairedHost') + ' · ' + d.host);
    },

    /* queries */
    byId: byId,
    stateOf: stateOf,
    stateKey: stateKey,
    nameOf: nameOf,
    brandOf: brandOf,
    typeLabel: function (d) { var x = TYPE_LABEL[d && d.type] || { zh: '设备', en: 'Device' }; return x[lang()] || x.zh; },
    pinned: pinned,
    loose: loose,
    visible: visible,
    remaining: remaining,
    remainText: remainText,
    history: history,
    fmtPct: fmtPct,
    inDnd: inDnd,

    /* mutations */
    pin: pin, rename: rename, hide: hide, forget: forget, setDev: setDev, refresh: refresh,
    notify: notify, addLog: addLog,

    /* prefs */
    getPref: getPref, setPref: setPref, resetPrefs: resetPrefs, setLang: setLang,

    /* wizard */
    wizardSet: wizardSet, wizardReset: wizardReset, wizardNext: wizardNext, wizardBack: wizardBack,

    /* i18n + format */
    t: t, lang: lang, time: time, agoText: agoText, escape: escape,

    /* lifecycle */
    on: on, emit: emit, init: init, reset: reset,

    /* output */
    logText: logText, exportLog: exportLog, diagText: diagText,

    /* constants */
    MAX_TASKBAR: 6
  };
})(window);
