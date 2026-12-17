(function () {
  'use strict';
  var tauri = window.__TAURI__ || (window.parent && window.parent !== window ? window.parent.__TAURI__ : undefined);
  var embedInvoke = (window.parent && window.parent !== window && window.parent.__vovAdaptInvoke) || null;
  var invoke = embedInvoke || (tauri && tauri.core && tauri.core.invoke);
  var $ = function (id) { return document.getElementById(id); };
  var candidates = [];
  var lastOutcome = null;

  function closeAdaptWindow() {
    if (window.parent && window.parent !== window) {
      try { window.parent.postMessage({ type: 'vov-adapt-close' }, '*'); } catch (e) {}
    } else {
      invoke('vov_adapt_close').catch(function () {});
    }
  }
  function shareBtnText() {
    var en = /^en/i.test(document.documentElement.lang || '') || (window.RP && window.RP.lang === 'en');
    return en ? 'Submit adaptation ticket' : '提交适配工单';
  }
  function syncShareCopy() {
    var btn = $('shareRule');
    if (!btn) return;
    btn.textContent = shareBtnText();
    btn.setAttribute('aria-label', shareBtnText());
  }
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
  function fillTargets() {
    var select = $('testTarget');
    if (!select) return;
    var previous = select.value || '';
    var c = selected();
    var collections = c && c.collections ? c.collections : [];
    select.innerHTML = '<option value="">自动（仅当规则只匹配一个端点）</option>' + collections.map(function (col) {
      var label = col.usagePage + ':' + col.usage + ' · in/out/feat ' +
        col.inputLen + '/' + col.outputLen + '/' + col.featureLen +
        (col.interface != null ? ' · MI_' + col.interface : '');
      return '<option value="' + esc(col.key) + '">' + esc(label) + '</option>';
    }).join('');
    if (previous && collections.some(function (col) { return col.key === previous; })) select.value = previous;
  }
  function pickCandidate() {
    var c = selected();
    if (!c) { fillTargets(); return; }
    var known = c.known && c.known[0];
    if (known && known.brand && known.brand !== 'unknown') $('brand').value = known.brand;
    if (c.product) $('model').value = c.product;
    if (known && (known.conn === 'rf' || known.conn === 'usb' || known.conn === 'bt')) {
      $('connection').value = known.conn;
    }
    fillTargets();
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
    var section = $('rules');
    var listEl = $('ruleList');
    if (!listEl) return;
    // Built-in rules keep running in the backend; the frontend no longer shows
    // their count/names. The saved-rules block exists only when the user has
    // imported rules it can actually manage.
    if (section) section.style.display = user.length ? '' : 'none';
    var navs = document.querySelectorAll('a[href="#rules"]');
    for (var i = 0; i < navs.length; i++) navs[i].style.display = user.length ? '' : 'none';
    listEl.innerHTML = user.map(function (r) {
      return '<div class="rule"><span class="name">' + esc(r.name) + ' <code>' + esc(r.id) + ' · ' + esc(r.io) +
        ' · ' + esc(r.vid) + ':' + esc(r.pid) + '</code></span>' +
        '<span class="pill">' + (r.verified ? '已验证' : '未实测') + '</span>' +
        '<button type="button" data-remove="' + esc(r.id) + '">删除</button></div>';
    }).join('');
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
    var testTarget = $('testTarget') ? $('testTarget').value : '';
    $('testResult').innerHTML = '<div class="res">正在向选定的唯一 HID collection 发送规则里的那一条查询…</div>';
    invoke('vov_adapt_test', { text: text, vidpid: vidpid, target: testTarget }).then(function (outcome) {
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
      $('shareRule').disabled = !outcome.ok;
      $('copyRulePackage').disabled = !outcome.ok;
      if (outcome.ok) {
        status('单目标实测成功：已记录本机实测回执，现在可以「保存规则」；也可以点「提交适配工单」分享给开发者。', 'ok');
      } else {
        status('未通过全部实测：确认设备已连接，检查规则里的 vid/pid、usage_page、usage、interface、三个报告长度、product_contains，并在「测试目标端点」选择正确端点后重试。', 'bad');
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
  function copyPackage(onOk) {
    var text = $('ruleText').value.trim();
    if (!text) { status('没有可复制的规则。', 'bad'); return; }
    var c = selected();
    invoke('vov_adapt_share', {
      text: text,
      vidpid: c ? c.vidpid : '',
      brand: ($('brand').value || '').trim(),
      model: ($('model').value || '').trim(),
      connection: $('connection').value || 'rf',
      open: false
    }).then(function (out) {
      if (!out || !out.ok) { status((out && out.error) || '生成提交包失败', 'bad'); return; }
      var text = out.json || '';
      var done = function () { status('提交包已复制。没有 GitHub 账号也可以把它发到 hyx110702@163.com。', 'ok'); };
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(done).catch(function () { fallback(text); });
      } else { fallback(text); }
      function fallback(value) {
        var box = $('prompt');
        var old = box.value; box.value = value; box.focus(); box.select();
        try { document.execCommand('copy'); done(); } catch (e) { status('复制失败：请手动复制 prompt 等文本框里的内容，或重试。', 'bad'); }
        box.value = old;
      }
    }).catch(function (error) { status('生成提交包失败：' + error, 'bad'); });
  }
  function shareRule() {
    var text = $('ruleText').value.trim();
    if (!text) { status('没有可提交的规则。', 'bad'); return; }
    var c = selected();
    var payload = {
      text: text,
      vidpid: c ? c.vidpid : '',
      brand: ($('brand').value || '').trim(),
      model: ($('model').value || '').trim(),
      connection: $('connection').value || 'rf',
      open: true
    };
    if (window.VOVHelp && VOVHelp.ticket && typeof VOVHelp.ticket.open === 'function') {
      VOVHelp.ticket.open({
        kind: 'adapt',
        brand: payload.brand,
        model: payload.model,
        conn: payload.connection,
        ruleText: text
      });
      status('已打开工单 · 新设备适配，并预填品牌、型号、连接方式和已写好的规则；补齐诊断后即可提交。', 'ok');
      return;
    }
    $('shareRule').disabled = true;
    invoke('vov_adapt_share', payload).then(function (out) {
      if (out && out.json && navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(out.json).catch(function () {});
      }
      if (out && out.ok) {
        var refNote = out.refId ? '（参考号 ' + out.refId + '）' : '';
        status((out.needsPaste
          ? '适配工单已生成' + refNote + '，提交包已复制；内容较长，未自动打开 GitHub，请手动打开 https://github.com/Ysto1oarX/VOV/issues/new 并粘贴提交包后点 Submit。没有 GitHub 账号可以改发 hyx110702@163.com。'
          : '适配工单已生成' + refNote + '，GitHub 新建 Issue 页面已打开（提交包已预填）：检查后点 Submit 即可。没有 GitHub 账号可以点「复制提交包」发到 hyx110702@163.com。'), 'ok');
      } else {
        status((out && out.error) || '提交失败：请重试或复制规则文本。', 'bad');
      }
    }).catch(function (error) {
      status('提交调用失败：' + error, 'bad');
    }).then(function () { $('shareRule').disabled = false; });
  }
  function removeRule(id) {
    invoke('vov_adapt_remove', { id: id }).then(function (outcome) {
      renderList(outcome.list);
      if (outcome.ok) status('已删除规则 ' + id + '。', 'ok');
      else status('删除失败：' + outcome.error, 'bad');
    }).catch(function (error) { status('删除调用失败：' + error, 'bad'); });
  }

  /* The scrollbar is the current skin's settings scrollbar: VOID keeps the
     native 8px square bar through CSS alone; AURORA and PORCELAIN attach the
     shared settings-scroll.js overlay (same rail, thumb and geometry). */
  function wireScrollbar() {
    var skin = document.body && document.body.getAttribute('data-skin');
    if (!window.VOVScroll || !skin) return;
    var host = skin === 'aurora' ? document.querySelector('.pane')
      : skin === 'porcelain' ? document.querySelector('.docscroll') : null;
    if (host) VOVScroll.attach(host, skin);
  }

  document.addEventListener('DOMContentLoaded', function () {
    syncShareCopy();
    wireScrollbar();
    if (!invoke) { status('当前页面不在 Tauri 外壳里，无法调用后端。', 'bad'); return; }
    $('candidate').addEventListener('change', pickCandidate);
    $('generate').addEventListener('click', generate);
    $('copyPrompt').addEventListener('click', copyPrompt);
    $('testRule').addEventListener('click', runTest);
    $('saveRule').addEventListener('click', saveRule);
    $('shareRule').addEventListener('click', shareRule);
    $('copyRulePackage').addEventListener('click', copyPackage);
    $('ruleText').addEventListener('input', function () { $('shareRule').disabled = true; $('copyRulePackage').disabled = true; });
    var ruleList = $('ruleList');
    if (ruleList) ruleList.addEventListener('click', function (event) {
      var button = event.target.closest('[data-remove]');
      if (button) removeRule(button.getAttribute('data-remove'));
    });
    $('close').addEventListener('click', closeAdaptWindow);
    document.addEventListener('keydown', function (event) {
      if (event.key === 'Escape' && event.target.tagName !== 'TEXTAREA') {
        closeAdaptWindow();
      }
    });
    // The window is preloaded hidden by the Rust shell. Report "painted" only
    // after both lists have arrived so the first visible frame is the real page.
    function announceReady() {
      Promise.all([loadCandidates(), loadList()]).catch(function () {}).then(function () {
        if (window.parent === window) setTimeout(function () { invoke('vov_adapt_ready').catch(function () {}); }, 0);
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
