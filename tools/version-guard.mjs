#!/usr/bin/env node
/* VOV · version guard
 *
 * One release number is read by the installer name, the Add/Remove entry, the
 * About page and the updater. Windows file properties hold four numbers and
 * semver tools hold three, so a number with five segments shows up as two
 * different versions in two places. The owner also reported that the AI moved
 * the number on its own and that it climbed a segment per fix.
 *
 * Run:
 *   node tools/version-guard.mjs        local, before a release: compares with
 *                                       the newest git tag
 *   node tools/version-guard.mjs --ci   CI: a tag build must carry the same
 *                                       number as the file
 *
 * Rules
 *   1. Once the number starts moving it is exactly MAJOR.MINOR.PATCH.
 *   2. One segment per release: PATCH+1, or MINOR+1 with PATCH 0, or MAJOR+1
 *      with the rest zero. 0.1.9 -> 0.2.7 fails.
 *   3. It never goes backwards.
 *   4. A tag build and the file must agree.
 *   5. A number equal to the newest tag means "no release started yet", the one
 *      state allowed to keep a legacy 4+ part number.
 *   6. Crossing to a new major version (0.x -> 1.0.0) needs --allow-major. Going
 *      1.0 means the interface stops changing freely; that is a decision, not a
 *      side effect of the numbers running out (they do not run out: semver has
 *      no ceiling, and Windows holds 65535 per field).
 *
 * The exit code is the verdict: 0 passes, 1 fails.
 */
import fs from 'node:fs';
import { execFileSync } from 'node:child_process';

const ci = process.argv.includes('--ci');
const allowMajor = process.argv.includes('--allow-major');
const results = [];
function check(id, ok, details = []) {
  results.push({ id, ok, details });
}

const STOCK = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
function numbers(text) {
  return String(text).trim().replace(/^v/i, '').split(/[.\-+]/).map((part) => Number.parseInt(part, 10) || 0);
}
function compare(a, b) {
  const length = Math.max(a.length, b.length);
  for (let i = 0; i < length; i += 1) {
    const x = a[i] || 0;
    const y = b[i] || 0;
    if (x !== y) return x > y ? 1 : -1;
  }
  return 0;
}

function newestTag() {
  try {
    const out = execFileSync('git', ['tag', '--list', 'v*', '--sort=-v:refname'], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    }).trim();
    return out ? out.split(/\r?\n/)[0] : null;
  } catch {
    return null;
  }
}

const cargo = fs.readFileSync('app/src-tauri/Cargo.toml', 'utf8');
const release = cargo.match(/^release-version = "([^"]+)"/m);
const version = release ? release[1] : null;

check('release-number-exists', Boolean(version), [
  '[package.metadata] release-version in app/src-tauri/Cargo.toml',
]);

if (ci) {
  const ref = process.env.GITHUB_REF || '';
  const tag = ref.startsWith('refs/tags/') ? ref.slice('refs/tags/'.length) : null;
  if (tag) {
    const tagged = tag.replace(/^v/i, '');
    check('tag-matches-release-number', version === tagged, [
      'tag says ' + tagged + ', the file says ' + version,
    ]);
    check('release-number-is-three-parts', STOCK.test(version || ''), [
      'a released number must be MAJOR.MINOR.PATCH, got ' + version,
    ]);
  } else {
    console.log('info: not a tag build, tag comparison skipped');
  }
} else {
  const tag = newestTag();
  if (!tag) {
    console.log('info: no v* tag in this clone, format check only');
    check('release-number-is-three-parts', STOCK.test(version || ''), [version]);
  } else {
    const tagged = tag.replace(/^v/i, '');
    if (version === tagged) {
      console.log('info: release number equals the newest tag ' + tag + ', so no release has started');
      console.log('info: the next release must move one segment; a 7-part legacy number stops here');
    } else {
      check('release-number-is-three-parts', STOCK.test(version || ''), [
        'got ' + version + ', expected MAJOR.MINOR.PATCH',
        'Windows file properties hold four numbers and semver holds three, so extra parts cannot be read back',
      ]);
      const previous = numbers(tagged);
      const next = numbers(version || '');
      check('release-number-moves-forward', compare(next, previous) > 0, [
        'newest tag is ' + tagged + ', the file says ' + version,
      ]);
      const base = previous.slice(0, 3);
      const oneStep =
        (next[0] === base[0] && next[1] === base[1] && next[2] === base[2] + 1) ||
        (next[0] === base[0] && next[1] === base[1] + 1 && next[2] === 0) ||
        (next[0] === base[0] + 1 && next[1] === 0 && next[2] === 0);
      check('only-one-segment-moved', oneStep, [
        'from ' + base.join('.') + ' to ' + next.slice(0, 3).join('.'),
        'allowed: patch+1 (a fix), minor+1 with patch 0 (a feature), major+1 with the rest 0',
      ]);
      check('major-version-has-explicit-approval', next[0] <= base[0] || allowMajor, [
        'from ' + base.join('.') + ' to ' + next.slice(0, 3).join('.') + ' crosses a major version',
        '1.0.0 promises the interface no longer changes freely; rerun with --allow-major only when that is the decision',
      ]);
    }
  }
}

/* Cargo and Tauri keep three segments. Drift is reported, never failed: the
 * About page and the updater read release-version, so these fields are cosmetic. */
const three = version ? version.split('.').slice(0, 3).join('.') : '';
const peers = [
  ['app/src-tauri/Cargo.toml', /^version = "([^"]+)"/m],
  ['app/src-tauri/tauri.conf.json', /"version": "([^"]+)"/],
  ['app/src-tauri/crates/vov-core/Cargo.toml', /^version = "([^"]+)"/m],
];
const drifted = [];
for (const [file, pattern] of peers) {
  const found = fs.readFileSync(file, 'utf8').match(pattern);
  if (!found) {
    drifted.push(file + ': no version field');
  } else if (found[1] !== three) {
    drifted.push(file + ': ' + found[1] + ' (release number starts with ' + three + ')');
  }
}

let failed = 0;
for (const r of results) {
  if (!r.ok) failed += 1;
  console.log((r.ok ? 'PASS ' : 'FAIL ') + r.id + (r.details.length ? '\n      ' + r.details.join('\n      ') : ''));
}
if (drifted.length) {
  console.log('WARN version fields that do not follow the release number (cosmetic, not a release blocker):');
  for (const line of drifted) console.log('      ' + line);
}
console.log('\n' + results.length + ' checks, ' + (results.length - failed) + ' passed, ' + failed + ' failed');
process.exit(failed ? 1 : 0);
