#!/usr/bin/env node
// Validate an AI-adapt-assistant submission GitHub Issue and append accepted
// rules to app/data/community-adapters.json. Run by the adapter-submission
// workflow; no credentials or network access are needed here.
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const resultFile = path.join(ROOT, 'community-ingest-result.md');
const outFile = process.env.GITHUB_OUTPUT || '';
const issue = process.env.ISSUE_NUMBER || '';
const body = process.env.ISSUE_BODY || '';
const FIELDS = ['id','name','brand','vid','pid','usage_page','usage','interface','input_len','output_len','feature_len','product_contains','query','io','kind','conn','expect','battery','charging','full','timeout_ms','evidence','verified'];
const IO = ['output','feature','get_feature','get_input','input'];
const KINDS = ['mouse','keyboard','headset','gamepad','receiver','unknown'];

function output(key, value) {
  if (outFile) fs.appendFileSync(outFile, key + '=' + String(value) + '\n');
}
function finish(accepted, outcome, lines) {
  fs.writeFileSync(resultFile, lines.join('\n') + '\n', 'utf8');
  output('accepted', accepted);
  output('outcome', outcome);
  process.stdout.write('adapter-ingest: accepted=' + accepted + ' outcome=' + outcome + '\n');
}
function reject(outcome, lines) { finish(0, outcome, lines); process.exit(0); }
function readJson(file) {
  try { return JSON.parse(fs.readFileSync(path.join(ROOT, file), 'utf8')); }
  catch (error) { return { __error: String(error) }; }
}
function extractSubmission(text) {
  const found = [];
  const re = /```(?:json)?[ \t]*\r?\n([\s\S]*?)```/gi;
  let match;
  while ((match = re.exec(text)) !== null) found.push(match[1]);
  found.push(text);
  for (const chunk of found) {
    try {
      const value = JSON.parse(chunk.trim());
      if (value && value.schema === 'vov-adapter-submission/1' && Array.isArray(value.rules)) return value;
    } catch (_) { /* try next block */ }
  }
  return null;
}
function hexByte(value, label) {
  if (typeof value !== 'string' || !/^(?:0x)?[0-9a-fA-F]{1,2}$/.test(value.trim())) return { error: label + ' 必须是一个字节的十六进制' };
  const byte = parseInt(value.trim().replace(/^0x/i, ''), 16);
  if (!Number.isInteger(byte) || byte < 0 || byte > 255) return { error: label + ' 必须是一个字节' };
  return { byte };
}
function checkFlag(raw, label) {
  if (raw == null) return null;
  if (typeof raw !== 'object' || Array.isArray(raw)) return label + ' 格式不合法';
  if (!Number.isInteger(raw.offset) || raw.offset < 0 || raw.offset >= 256) return label + '.offset 不合法';
  const mask = hexByte(raw.mask, label + '.mask');
  if (mask.error) return mask.error;
  if (mask.byte === 0) return label + '.mask 不能为 0';
  const value = hexByte(raw.value, label + '.value');
  if (value.error) return value.error;
  if (raw.invert != null && typeof raw.invert !== 'boolean') return label + '.invert 必须是布尔值';
  return null;
}
function checkRule(raw) {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return { error: 'rule 不是一个对象' };
  const extra = Object.keys(raw).filter((key) => !FIELDS.includes(key));
  if (extra.length) return { error: '包含不认识的字段: ' + extra.join(', ') };
  if (typeof raw.id !== 'string' || !/^[a-z0-9._-]{1,40}$/.test(raw.id)) return { error: 'id 必须是 1-40 位小写字母/数字/._-' };
  if (typeof raw.name !== 'string' || !raw.name.trim() || [...raw.name].length > 64) return { error: 'name 必须是 1-64 个字符' };
  for (const key of ['vid', 'pid']) {
    if (typeof raw[key] !== 'string' || !/^(?:\*|[0-9a-fA-F]{4})$/.test(raw[key])) return { error: key + ' 必须是四位十六进制或 *' };
  }
  if (raw.brand != null && typeof raw.brand !== 'string') return { error: 'brand 必须是字符串' };
  if (typeof raw.io !== 'string' || !IO.includes(raw.io)) return { error: 'io 必须是 ' + IO.join(' / ') };
  const active = raw.io === 'output' || raw.io === 'feature';
  if (active && (raw.vid === '*' || raw.pid === '*')) return { error: '主动查询规则不能使用通配 vid/pid' };
  for (const key of ['usage_page', 'usage']) {
    if (raw[key] != null && (typeof raw[key] !== 'string' || !/^(?:0x)?[0-9a-fA-F]{1,4}$/.test(raw[key].trim()))) return { error: key + ' 必须是十六进制' };
  }
  if (active && (raw.usage_page == null || raw.usage == null)) return { error: '主动查询规则必须固定 usage_page 和 usage' };
  if (raw.interface != null && (!Number.isInteger(raw.interface) || raw.interface < 0 || raw.interface > 255)) return { error: 'interface 必须是 0..255 整数' };
  for (const key of ['input_len', 'output_len', 'feature_len']) {
    if (raw[key] != null && (!Number.isInteger(raw[key]) || raw[key] < 0 || raw[key] > 65535)) return { error: key + ' 必须是 0..65535 整数' };
  }
  if (raw.product_contains != null && (typeof raw.product_contains !== 'string' || !raw.product_contains.trim() || [...raw.product_contains].length > 80)) return { error: 'product_contains 必须是非空短字符串' };
  if (raw.kind != null && (typeof raw.kind !== 'string' || !KINDS.includes(raw.kind))) return { error: 'kind 不合法' };
  if (typeof raw.conn !== 'string' || !['rf','usb','bt'].includes(raw.conn)) return { error: 'conn 必须是 rf / usb / bt' };
  if (raw.query != null && typeof raw.query !== 'string') return { error: 'query 必须是十六进制字符串' };
  const query = (raw.query || '').trim();
  if (active && !query) return { error: 'io=' + raw.io + ' 需要非空 query' };
  if (!active && query) return { error: 'io=' + raw.io + ' 不发送数据，query 必须留空' };
  if (query) {
    if (!/^(?:[0-9a-fA-F]{2}(?:\s+|$))+$/.test(query)) return { error: 'query 不是有效的十六进制字节' };
    if (query.trim().split(/\s+/).length > 128) return { error: 'query 超过 128 字节' };
  }
  if (!raw.battery || typeof raw.battery !== 'object' || Array.isArray(raw.battery) || !Number.isInteger(raw.battery.offset) || raw.battery.offset < 0 || raw.battery.offset >= 256) {
    return { error: '缺少合法的 battery.offset' };
  }
  if (raw.battery.mask != null) {
    const mask = hexByte(raw.battery.mask, 'battery.mask');
    if (mask.error) return mask.error;
    if (mask.byte === 0) return { error: 'battery.mask 不能为 0' };
  }
  if (raw.battery.scale != null && (typeof raw.battery.scale !== 'number' || !Number.isFinite(raw.battery.scale) || raw.battery.scale <= 0)) return { error: 'battery.scale 必须是正数' };
  if (raw.battery.add != null && (typeof raw.battery.add !== 'number' || !Number.isFinite(raw.battery.add))) return { error: 'battery.add 必须是数字' };
  if (raw.battery.invert != null && typeof raw.battery.invert !== 'boolean') return { error: 'battery.invert 必须是布尔值' };
  if (raw.expect != null) {
    if (!Array.isArray(raw.expect)) return { error: 'expect 必须是数组' };
    for (let i = 0; i < raw.expect.length; i++) {
      const item = raw.expect[i];
      if (!item || typeof item !== 'object' || Array.isArray(item)) return { error: 'expect[' + i + '] 格式不合法' };
      if (!Number.isInteger(item.offset) || item.offset < 0 || item.offset >= 256) return { error: 'expect[' + i + '].offset 不合法' };
      const mask = hexByte(item.mask, 'expect[' + i + '].mask');
      if (mask.error) return mask.error;
      if (mask.byte === 0) return { error: 'expect[' + i + '].mask 不能为 0' };
      const value = hexByte(item.value, 'expect[' + i + '].value');
      if (value.error) return value.error;
    }
  }
  for (const key of ['charging', 'full']) {
    const error = checkFlag(raw[key], key);
    if (error) return { error };
  }
  if (raw.timeout_ms != null && (!Number.isInteger(raw.timeout_ms) || raw.timeout_ms <= 0 || raw.timeout_ms > 3000)) return { error: 'timeout_ms 必须是 1..3000 整数' };
  if (raw.verified != null && raw.verified !== false) return { error: '提交包不能自报 verified=true' };
  return { rule: raw };
}
try {
  if (!body.trim()) reject('invalid', ['### VOV 适配提交：未收录', '', 'Issue 正文是空的。请在 AI 适配助手中点「提交给 VOV」重新生成，或编辑本 Issue 补上提交包。']);
  const submission = extractSubmission(body);
  if (!submission) reject('invalid', ['### VOV 适配提交：未收录', '', '没有找到 \`\`\`json 代码块里的 vov-adapter-submission/1 提交包。请在 AI 适配助手中点「提交给 VOV」重新生成 Issue 正文。']);
  const adapters = readJson('app/data/adapters.json');
  const community = readJson('app/data/community-adapters.json');
  if (adapters.__error || !Array.isArray(adapters.rules)) throw new Error('adapters.json 读取失败: ' + adapters.__error);
  if (community.__error || !Array.isArray(community.rules)) throw new Error('community-adapters.json 读取失败: ' + community.__error);
  const existingIds = new Set([...adapters.rules, ...community.rules].map((rule) => rule && rule.id));
  const accepted = [];
  const rejected = [];
  for (const raw of submission.rules) {
    const checked = checkRule(raw);
    if (checked.error) { rejected.push((raw && raw.id ? raw.id : '(无 id)') + ' — ' + checked.error); continue; }
    if (existingIds.has(raw.id)) { rejected.push(raw.id + ' — 已有同名规则，不重复收录'); continue; }
    existingIds.add(raw.id);
    accepted.push(raw);
  }
  const device = submission.device || {};
  const label = [device.brand || '未填品牌', device.model || '未填型号', device.vidpid || ''].filter(Boolean).join(' · ');
  if (!accepted.length) {
    reject('invalid', ['### VOV 适配提交：未收录', '', '本次提交没有可加入社区规则池的新规则。', '', ...rejected.map((item) => '- ' + item), '', '修改后直接编辑本 Issue，流水线会自动重跑。']);
  }
  community.rules.push(...accepted);
  fs.writeFileSync(path.join(ROOT, 'app/data/community-adapters.json'), JSON.stringify({ version: 1, rules: community.rules }, null, 2) + '\n', 'utf8');
  finish(accepted.length, 'accepted', [
    '### VOV 适配提交：已自动收录',
    '',
    '设备：' + (label || '未命名设备'),
    '',
    '本次通过自动校验的规则：',
    ...accepted.map((rule) => '- `' + rule.id + '` — ' + rule.name),
    ...(rejected.length ? ['', '未收录：', ...rejected.map((item) => '- ' + item)] : []),
    '',
    '这条提交已通过格式/只读安全检查，自动测试通过后就会合并进 main 的社区规则池；VOV 0.11.2+ 会自动拉取，不需要再手动操作。'
  ]);
} catch (error) {
  reject('error', ['### VOV 适配提交：自动处理失败', '', String(error && error.message || error), '', '这通常是仓库侧文件异常，请稍后编辑本 Issue 重试。']);
}
