#!/usr/bin/env node
// 极简 CDP 驱动：Node 22 自带 WebSocket，不依赖任何 npm 包。
// 用法：
//   node cdp.cjs launch  --port 9222 --profile <dir> [--url <u>]
//   node cdp.cjs js      --file <js.txt>
//   node cdp.cjs goto    --url <u>
//   node cdp.cjs shot    --file <png>
//   node cdp.cjs upload  --file <pdf> --name <name> --sel <css>
//   node cdp.cjs mouse   --x 100 --y 200 [--type click]
//   node cdp.cjs targets
//   node cdp.cjs printpdf --url <file:///...> --out <pdf>
//   node cdp.cjs close
'use strict';
const fs = require('fs');
const path = require('path');
const { spawn } = require('child_process');

function arg(name, def) {
  const i = process.argv.indexOf('--' + name);
  return i > 0 && i + 1 < process.argv.length ? process.argv[i + 1] : def;
}
const PORT = parseInt(arg('port', '9222'), 10);

async function httpJson(pathname) {
  const res = await fetch(`http://127.0.0.1:${PORT}${pathname}`);
  return await res.json();
}

async function pickTarget() {
  const list = await httpJson('/json/list');
  const pages = list.filter(t => t.type === 'page');
  if (!pages.length) throw new Error('no page target');
  // 优先 boss 页面，其次非 about:blank
  const zp = pages.find(p => /zhipin\.com/.test(p.url));
  if (zp) return zp;
  const nonBlank = pages.find(p => !/^about:blank/.test(p.url));
  return nonBlank || pages[0];
}

class CDP {
  constructor(wsUrl) {
    this.ws = new WebSocket(wsUrl);
    this.id = 0;
    this.pending = new Map();
    this.ready = new Promise((res, rej) => {
      this.ws.onopen = () => res();
      this.ws.onerror = e => rej(new Error('ws error'));
      this.ws.onmessage = ev => {
        let msg;
        try { msg = JSON.parse(ev.data); } catch { return; }
        if (msg.id && this.pending.has(msg.id)) {
          const { resolve, reject } = this.pending.get(msg.id);
          this.pending.delete(msg.id);
          if (msg.error) reject(new Error(JSON.stringify(msg.error)));
          else resolve(msg.result);
        }
      };
    });
  }
  send(method, params = {}, timeout = 60000) {
    const id = ++this.id;
    return new Promise(async (resolve, reject) => {
      await this.ready.catch(reject);
      const t = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error('timeout: ' + method));
      }, timeout);
      this.pending.set(id, {
        resolve: v => { clearTimeout(t); resolve(v); },
        reject: e => { clearTimeout(t); reject(e); },
      });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  close() { try { this.ws.close(); } catch {} }
}

async function evalJs(c, expression) {
  const r = await c.send('Runtime.evaluate', {
    expression, awaitPromise: true, returnByValue: true, userGesture: true,
  }, 120000);
  if (r.exceptionDetails) {
    throw new Error('JS exception: ' + JSON.stringify(r.exceptionDetails.exception && r.exceptionDetails.exception.description || r.exceptionDetails.text));
  }
  return r.result ? r.result.value : null;
}

(async () => {
  const cmd = process.argv[2];
  try {
    if (cmd === 'launch') {
      const profile = arg('profile');
      const url = arg('url', 'about:blank');
      const chrome = [
        'C:/Program Files/Google/Chrome/Application/chrome.exe',
        'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
        'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
      ].find(p => fs.existsSync(p));
      if (!chrome) throw new Error('browser not found');
      const args = [
        `--remote-debugging-port=${PORT}`,
        `--user-data-dir=${profile}`,
        '--no-first-run', '--no-default-browser-check',
        '--disable-blink-features=AutomationControlled',
        '--window-size=1600,1000', '--window-position=40,10',
        '--disable-features=Translate', '--lang=zh-CN',
        url,
      ];
      const p = spawn(chrome, args, { detached: true, stdio: 'ignore' });
      p.unref();
      // 等端口起来
      for (let i = 0; i < 60; i++) {
        await new Promise(r => setTimeout(r, 500));
        try {
          const v = await httpJson('/json/version');
          if (v && v.webSocketDebuggerUrl) { console.log(JSON.stringify({ ok: true, browser: v.Browser })); return; }
        } catch {}
      }
      throw new Error('chrome not ready');
    }

    if (cmd === 'targets') {
      const list = await httpJson('/json/list');
      console.log(JSON.stringify(list.map(t => ({ type: t.type, url: t.url, title: t.title })), null, 1));
      return;
    }

    if (cmd === 'close') {
      const t = await pickTarget();
      const c = new CDP(t.webSocketDebuggerUrl);
      await c.ready;
      await c.send('Browser.close').catch(() => {});
      c.close();
      console.log(JSON.stringify({ ok: true }));
      return;
    }

    const t = await pickTarget();
    const c = new CDP(t.webSocketDebuggerUrl);
    await c.ready;

    if (cmd === 'js') {
      const code = process.argv.includes('--stdin')
        ? fs.readFileSync(0, 'utf8')
        : fs.readFileSync(arg('file'), 'utf8');
      const v = await evalJs(c, code);
      console.log(JSON.stringify({ ok: true, value: v }));
    } else if (cmd === 'goto') {
      const url = arg('url');
      await c.send('Page.enable');
      await c.send('Page.navigate', { url });
      // 等 readyState complete（最多 30s）
      let state = '';
      for (let i = 0; i < 150; i++) {
        await new Promise(r => setTimeout(r, 200));
        try { state = await evalJs(c, 'document.readyState'); } catch {}
        if (state === 'complete') break;
      }
      console.log(JSON.stringify({ ok: true, state, url: await evalJs(c, 'location.href') }));
    } else if (cmd === 'shot') {
      const r = await c.send('Page.captureScreenshot', { format: 'png' }, 30000);
      fs.writeFileSync(arg('file'), Buffer.from(r.data, 'base64'));
      console.log(JSON.stringify({ ok: true }));
    } else if (cmd === 'upload') {
      const file = arg('file');
      const name = arg('name', path.basename(file));
      const sel = arg('sel');
      const b64 = fs.readFileSync(file).toString('base64');
      const expr = `(() => {
        const el = document.querySelector(${JSON.stringify(sel)});
        if (!el) return 'no-input';
        const bin = atob(${JSON.stringify(b64)});
        const buf = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) buf[i] = bin.charCodeAt(i);
        const f = new File([buf], ${JSON.stringify(name)}, { type: 'application/pdf' });
        const dt = new DataTransfer();
        dt.items.add(f);
        el.files = dt.files;
        el.dispatchEvent(new Event('input', { bubbles: true }));
        el.dispatchEvent(new Event('change', { bubbles: true }));
        return el.files.length;
      })()`;
      const v = await evalJs(c, expr);
      console.log(JSON.stringify({ ok: true, value: v }));
    } else if (cmd === 'mouse') {
      const x = parseFloat(arg('x')), y = parseFloat(arg('y'));
      const type = arg('type', 'click');
      if (type === 'move') {
        await c.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
      } else {
        await c.send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', buttons: 1, clickCount: 1 });
        await new Promise(r => setTimeout(r, 40));
        await c.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', buttons: 0, clickCount: 1 });
      }
      console.log(JSON.stringify({ ok: true }));
    } else if (cmd === 'type') {
      const text = arg('text', '');
      const enter = process.argv.includes('--enter');
      await c.send('Input.insertText', { text });
      await new Promise(r => setTimeout(r, 150));
      if (enter) {
        await c.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13 });
        await c.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13 });
      }
      console.log(JSON.stringify({ ok: true }));
    } else if (cmd === 'printpdf') {
      const url = arg('url');
      const out = arg('out');
      await c.send('Page.enable');
      await c.send('Page.navigate', { url });
      await new Promise(r => setTimeout(r, 1200));
      try { await evalJs(c, 'document.fonts.ready.then(()=>1)'); } catch {}
      const r = await c.send('Page.printToPDF', {
        printBackground: true, preferCSSPageSize: true,
        marginTop: 0, marginBottom: 0, marginLeft: 0, marginRight: 0,
      }, 60000);
      fs.writeFileSync(out, Buffer.from(r.data, 'base64'));
      console.log(JSON.stringify({ ok: true, bytes: fs.statSync(out).size }));
    } else {
      throw new Error('unknown cmd: ' + cmd);
    }
    c.close();
  } catch (e) {
    console.log(JSON.stringify({ ok: false, error: String(e && e.message || e) }));
    process.exit(1);
  }
})();
