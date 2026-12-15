(function () {
  'use strict';
  var tauri = window.__TAURI__;
  var invoke = tauri && tauri.core && tauri.core.invoke;
  var $ = function (id) { return document.getElementById(id); };
  var candidates = [];
  var lastOutcome = null;

  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (ch) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch];
    });
  }
  function status(text, cls) {
    var el = $('status');
    el.textContent = text || '';
    el.className = 'status' + (cls ? ' ' + cls : '');
  }
  function selected() {
    var value = $('candidate').value;
    for (var i = 0; i < candidates.length; i++) {
      if (candidates[i].key === value) return candidates[i];
    }
    return null;
  }
  function candidatesFrom(list) {
    return (list || []).map(function (c, i) {
      return Object.assign({ key: c.vidpid + '|' + c.product + '|' + i }, c);
    });
  }
  function connLabel(conn) {
    return conn === 'usb' ? 'USB' : conn === 'bt' ? '蓝牙' : '2.4G / 无线';
  }
  function describeCandidate(c) {
    if (!c) { $('candidateInfo').textContent = ''; return; }
    var parts = [];
    parts.push('VID:PID ' + c.vidpid);
    parts.push('类型 ' + (c.kind || 'unknown'));
    parts.push('HID collection ' + (c.collections || []).length + ' 个');
    if (c.known && c.known.length) {
      var k = c.known[0];
      parts.push('VOV 当前：' + k.protocol + ' · ' + (k.stateKey || '') + ' · ' + (k.battery == null ? '—' : k.battery + '%'));
    } else {
      parts.push('VOV 目前没有这台设备的读数行');
    }
    $('candidateInfo').textContent = parts.join(' · ');
  }
  function pickCandidate() {
    var c = selected();
    describeCandidate(c);
    if (!c) return;
    var known = c.known && c.known[0];
    if (known && known.brand && known.brand !== 'unknown') $('brand').value = known.brand;
    if (c.product) $('model').value = c.product;
    if (known && (known.conn === 'rf' || known.conn === 'usb' || known.conn === 'bt')) {
      $('connection').value = known.conn;
    }
  }
  function loadCandidates() {
    return invoke('vov_adapt_candidates').then(function (list) {
      candidates = candidatesFrom(list);
      var sel = $('candidate');
      sel.innerHTML = '<option value="">— 选择设备 —</option>' + candidates.map(function (c) {
        return '<option value="' + esc(c.key) + '">' + esc(c.product || '(无产品名)') + ' · ' + esc(c.vidpid) +
          ' · ' + esc(c.kind || 'unknown') + '</option>';
      }).join('');
      var auto = null;
      for (var i = 0; i < candidates.length; i++) {
        var c = candidates[i];
        var unread = c.known.length && c.known.some(function (k) { return k.stateKey === 'unknown' || k.stateKey === 'offline' || !k.battery; });
        if (unread) { auto = c; break; }
      }
      if (!auto && candidates.length) auto = candidates[0];
      if (auto) { sel.value = auto.key; pickCandidate(); }
    }).catch(function (error) {
      status('读取设备列表失败：' + error, 'bad');
    });
  }
  function renderList(list) {
    list = list || { builtin: [], user: [] };
    var user = list.user || [];
    var builtin = list.builtin || [];
    var html = '<div class="rule"><span class="name">内置规则：' + builtin.length + ' 条</span>' +
      '<code>' + esc(builtin.map(function (r) { return r.name; }).join('、')) + '</code></div>';
    if (!user.length) {
      html += '<div class="rule"><span class="name muted">还没有导入的用户规则</span></div>';
    } else {
      html += user.map(function (r) {
        return '<div class="rule"><span class="name">' + esc(r.name) + ' <code>' + esc(r.id) + ' · ' + esc(r.io) +
          ' · ' + esc(r.vid) + ':' + esc(r.pid) + '</code></span>' +
          '<span class="pill">' + (r.verified ? '已验证' : '未实测') + '</span>' +
          '<button type="button" data-remove="' + esc(r.id) + '">删除</button></div>';
      }).join('');
    }
    $('rules').innerHTML = html;
  }
  function loadList() {
    return invoke('vov_adapt_list').then(function (list) {
      renderList(list);
    }).catch(function (error) {
      status('读取规则列表失败：' + error, 'bad');
    });
  }
  function generate() {
    var c = selected();
    if (!c) {
      status('先在上面的下拉框选一台设备。没有出现在列表里？插上接收器或数据线后再打开本窗口。', 'bad');
      return;
    }
    var model = $('model').value.trim() || c.product || '';
    var brand = $('brand').value.trim() || '';
    var connection = $('connection').value || 'rf';
    $('generate').disabled = true;
    status('正在采集只读诊断并生成提示词…', '');
    invoke('vov_adapt_prompt', { vidpid: c.vidpid, brand: brand, model: model, connection: connection })
      .then(function (prompt) {
        $('prompt').value = prompt;
        $('copyPrompt').disabled = false;
        status('提示词已生成。复制后交给任意 Agent，回答里的 JSON 代码块粘回第 3 步。', 'ok');
      })
      .catch(function (error) {
        status('生成失败：' + error, 'bad');
      })
      .then(function () { $('generate').disabled = false; });
  }
  function copyPrompt() {
    var text = $('prompt').value;
    if (!text) return;
    var done = function () { status('提示词已复制。', 'ok'); };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(done).catch(fallback);
    } else fallback();
    function fallback() {
      var box = $('prompt');
      box.focus(); box.select();
      try { document.execCommand('copy'); done(); } catch (e) { status('复制失败，请手动全选提示词复制。', 'bad'); }
      box.setSelectionRange(0, 0);
    }
  }
  function runTest() {
    var text = $('ruleText').value.trim();
    if (!text) { status('先把 Agent 返回的规则 JSON 粘进文本框。', 'bad'); return; }
    var c = selected();
    var vidpid = c ? c.vidpid : '';
    $('testRule').disabled = true;
    $('testResult').innerHTML = '<div class="res">正在向匹配的 HID collection 发送规则里的那一条查询…</div>';
    invoke('vov_adapt_test', { text: text, vidpid: vidpid }).then(function (outcome) {
      lastOutcome = outcome;
      var html = '';
      if (outcome.error) html += '<div class="res bad"><span class="tag">格式错误</span>' + esc(outcome.error) + '</div>';
      (outcome.rows || []).forEach(function (row) {
        html += '<div class="res ' + (row.ok ? 'ok' : 'bad') + '">' +
          '<span class="tag">' + (row.ok ? '读数成功' : '失败') + '</span>' +
          esc(row.ruleName) + ' · ' + esc(row.target) +
          (row.ok ? ' · 电量 ' + row.battery + '% · 充电 ' + (row.charging === true ? '是' : row.charging === false ? '否' : '未知') : '') +
          '<span class="raw">' + esc(row.ok ? row.note + (row.raw ? '  回包: ' + row.raw : '') : row.note) + '</span></div>';
      });
      if (!(outcome.rows || []).length && !outcome.error) html += '<div class="res">没有结果。</div>';
      $('testResult').innerHTML = html;
      if (outcome.ok) {
        status('实测成功：至少一条规则读到了真实电量。确认无误后点「保存规则」。', 'ok');
      } else {
        status('没有读到有效电量。检查设备是否已连接、规则里的 vid/pid/usage 过滤是否正确。', 'bad');
      }
    }).catch(function (error) {
      status('实测调用失败：' + error, 'bad');
    }).then(function () { $('testRule').disabled = false; });
  }
  function saveRule() {
    var text = $('ruleText').value.trim();
    if (!text) { status('没有可保存的规则。', 'bad'); return; }
    invoke('vov_adapt_save', { text: text }).then(function (outcome) {
      renderList(outcome.list);
      if (outcome.ok) {
        status('已保存 ' + outcome.saved.length + ' 条规则：' + outcome.saved.join(', ') + '。下一次扫描会用上它们；「立即刷新」后看面板。', 'ok');
      } else {
        status('保存失败：' + outcome.error, 'bad');
      }
    }).catch(function (error) { status('保存调用失败：' + error, 'bad'); });
  }
  function removeRule(id) {
    invoke('vov_adapt_remove', { id: id }).then(function (outcome) {
      renderList(outcome.list);
      if (outcome.ok) status('已删除规则 ' + id + '。', 'ok');
      else status('删除失败：' + outcome.error, 'bad');
    }).catch(function (error) { status('删除调用失败：' + error, 'bad'); });
  }

  document.addEventListener('DOMContentLoaded', function () {
    if (!invoke) { status('当前页面不在 Tauri 外壳里，无法调用后端。', 'bad'); return; }
    $('candidate').addEventListener('change', pickCandidate);
    $('generate').addEventListener('click', generate);
    $('copyPrompt').addEventListener('click', copyPrompt);
    $('testRule').addEventListener('click', runTest);
    $('saveRule').addEventListener('click', saveRule);
    $('rules').addEventListener('click', function (event) {
      var button = event.target.closest('[data-remove]');
      if (button) removeRule(button.getAttribute('data-remove'));
    });
    $('close').addEventListener('click', function () { invoke('vov_adapt_close').catch(function () {}); });
    document.addEventListener('keydown', function (event) {
      if (event.key === 'Escape' && event.target.tagName !== 'TEXTAREA') {
        invoke('vov_adapt_close').catch(function () {});
      }
    });
    // The window is preloaded hidden by the Rust shell. Report "painted" only
    // after both lists have arrived so the first visible frame is the real page.
    function announceReady() {
      Promise.all([loadCandidates(), loadList()]).catch(function () {}).then(function () {
        setTimeout(function () { invoke('vov_adapt_ready').catch(function () {}); }, 0);
      });
    }
    announceReady();
    if (tauri && tauri.event && tauri.event.listen) {
      // Reopening a hidden, already loaded window must not re-render it; just
      // refresh device candidates and the rules list in place.
      tauri.event.listen('vov://adapt-open', function () {
        loadCandidates();
        loadList();
      }).catch(function () {});
    }
  });
})();
