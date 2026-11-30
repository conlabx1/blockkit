pub const HTML: &str = r###"<!doctype html>
<html lang="ko">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Blockkit 공방</title>
<style>
:root{
  --bg:#f4efe6;--panel:#fffdf9;--ink:#2b241f;--muted:#6f645b;--line:#dfd6c8;
  --brick:#b34c2f;--brick-dark:#8d3820;--ok:#3d7a4f;--skip:#b88a28;--fail:#d64527;
  --accent:#2c5e8a;
}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--ink);font-family:-apple-system,"Apple SD Gothic Neo","Malgun Gothic",sans-serif;height:100vh;display:flex;flex-direction:column}
header{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:12px 18px;background:#3a2f28;color:#fff;flex-wrap:wrap}
.brand{display:flex;align-items:center;gap:10px}
.brand h1{margin:0;font-size:18px;letter-spacing:-0.3px}
.badge{font-size:12px;padding:3px 9px;border-radius:99px;background:rgba(255,255,255,.16);color:#f7efe4}
.toolbar{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
button{cursor:pointer;border:1px solid transparent;border-radius:8px;padding:8px 13px;font-size:13px;font-weight:600;transition:.15s}
button.primary{background:var(--brick);color:#fff}
button.primary:hover{background:var(--brick-dark)}
button.soft{background:#ede5d8;color:var(--ink);border-color:#d4c7b4}
button.soft:hover{background:#e2d7c5}
button.ghost{background:rgba(255,255,255,.14);color:#fff;border-color:rgba(255,255,255,.22)}
button.ghost:hover{background:rgba(255,255,255,.24)}
button.okbtn{background:var(--ok);color:#fff}
button:disabled{opacity:.55;cursor:not-allowed}

.workspace{flex:1;min-height:0;display:grid;grid-template-columns:330px 1fr 360px;gap:12px;padding:12px}
@media(max-width:1120px){.workspace{grid-template-columns:1fr;height:auto}}
.col{background:var(--panel);border:1px solid var(--line);border-radius:12px;display:flex;flex-direction:column;min-height:0;overflow:hidden;box-shadow:0 2px 8px rgba(43,36,31,.05)}
.col-head{padding:12px 14px;border-bottom:1px solid var(--line);display:flex;align-items:center;justify-content:space-between;gap:8px;background:#faf6ef}
.col-head h2{margin:0;font-size:15px}
.col-body{flex:1;min-height:0;overflow-y:auto;padding:14px}

/* 채팅 */
.chat-log{display:flex;flex-direction:column;gap:10px}
.msg{padding:10px 12px;border-radius:10px;font-size:13.5px;line-height:1.5;white-space:pre-wrap;word-break:break-word}
.msg.user{align-self:flex-end;background:#e8eff7;border:1px solid #c9d9eb;max-width:88%}
.msg.bot{align-self:flex-start;background:#f8f3eb;border:1px solid var(--line);max-width:95%}
.proposal-card{margin-top:8px;padding:10px;border-radius:8px;background:#fff;border:1.5px solid #d5a353}
.proposal-card h4{margin:0 0 6px;font-size:13px}
.proposal-card ul{margin:4px 0 8px;padding-left:18px;font-size:12.5px}
.quick-prompts{display:flex;flex-wrap:wrap;gap:6px;padding:8px 14px 0}
.quick-chip{font-size:12px;padding:5px 9px;border-radius:99px;background:#f1e8da;color:var(--ink);border:1px solid #dccdb8}
.chat-form{padding:10px 12px;border-top:1px solid var(--line);display:flex;gap:8px;background:#faf6ef}
.chat-form textarea{flex:1;resize:none;border:1px solid #cfc2af;border-radius:8px;padding:8px 10px;font:inherit;font-size:13px;height:52px}

/* 벽돌집 */
.status-banner{padding:12px 14px;border-radius:10px;color:#fff;background:#5e564f;display:flex;align-items:center;justify-content:space-between;gap:10px;border-left:8px solid var(--ok)}
.status-banner.fail{border-left-color:var(--fail)}
.status-banner.skip{border-left-color:var(--skip)}
.status-banner h3{margin:0;font-size:16px}
.status-banner p{margin:4px 0 0;font-size:12.5px;opacity:.92}
.gate-strip{display:flex;flex-wrap:wrap;gap:6px;margin-top:10px}
.gate-pill{font-size:12px;padding:4px 9px;border-radius:99px;background:#f2ece2;border:1px solid var(--line)}
.gate-pill.ok{background:#e7f4eb;border-color:#b7dec3;color:#245433}
.gate-pill.skip{background:#faf2dc;border-color:#e4cd8d;color:#6c5218}
.gate-pill.fail{background:#fde9e4;border-color:#f2b6a9;color:#93230f}

.house-stage{margin-top:14px;padding:18px 12px 0;border-radius:12px;background:linear-gradient(#eef3f6,#ece6dc);border:1px solid var(--line);overflow-x:auto;text-align:center}
.site{position:relative;display:inline-flex;flex-direction:column;padding:0 48px;margin-top:14px}
.roof-wrap{position:relative;height:74px;margin:0 -14px}
.roof-svg{width:100%;height:74px;display:block}
.chimney{position:absolute;top:2px;right:22%;width:18px;height:42px;background:repeating-linear-gradient(180deg,#9a4229 0 7px,#b9b0a3 7px 9px);border-top:4px solid #4a3b34}
.smoke{position:absolute;border-radius:50%;background:rgba(160,156,150,.55)}
.smoke.s1{width:10px;height:10px;top:-11px;left:4px}
.smoke.s2{width:14px;height:14px;top:-25px;left:9px}
.walls{display:flex;gap:4px;padding:4px;background:#b9b0a3;justify-content:center}
.unit-col{display:flex;flex-direction:column;gap:4px;min-width:116px;padding:6px;background:rgba(255,255,255,.22);border-radius:4px;cursor:pointer;border:2px solid transparent}
.unit-col:hover,.unit-col.selected{border-color:#2c5e8a;background:rgba(255,255,255,.55)}
.unit-tag{font-size:11.5px;font-weight:700;padding:3px 7px;border-radius:4px;background:#efe8da;border:1.5px solid #8c7b62;color:#3a2f2a;white-space:nowrap}
.unit-col.door .unit-tag{background:#dcecf7;border-color:#6990b0}
.site.done .unit-col.door .unit-tag{background:#fff3be;border-color:#c69a2c}
.rule-bricks{display:flex;flex-wrap:wrap;gap:3px;justify-content:center}
.rbrick{font-size:10.5px;font-weight:700;padding:4px 7px;border-radius:2px;background:var(--brick);color:#fff;box-shadow:inset 0 -2px rgba(0,0,0,.2)}
.rbrick.fail{background:#2f2622;color:#ff9b85;box-shadow:inset 0 0 0 1.5px var(--fail)}
.base-bar{margin:0 -8px;padding:6px 12px;background:#aaa59d;font-size:11.5px;font-weight:700;color:#2f2822;border-radius:2px}
.base-bar.fail{background:#c99b5f;outline:2px dashed var(--fail)}
.ground{height:18px;margin:0 -48px;background:#a3896c;border-radius:0 0 8px 8px}
.site.done .ground{background:linear-gradient(#6fa85a 0 7px,#8b6b4a 7px)}
.scaffold{position:absolute;top:24px;bottom:18px;width:28px;border-left:3px solid #7d8288;border-right:3px solid #7d8288;background:repeating-linear-gradient(180deg,transparent 0 22px,#b07a3f 22px 26px)}
.scaffold.left{left:8px}.scaffold.right{right:8px}

.drawer-box{margin-top:16px}
.drawer-box h3{margin:0 0 8px;font-size:14px}
.catalog-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(200px,1fr));gap:8px}
.cat-card{border:1px solid var(--line);border-radius:10px;padding:10px;background:#faf6ef;display:flex;flex-direction:column;justify-content:space-between;gap:8px}
.cat-card h4{margin:0;font-size:13.5px}
.cat-card p{margin:4px 0 0;font-size:12px;color:var(--muted);line-height:1.4}

/* 오른쪽 패널 */
.tabs{display:flex;gap:6px}
.tab{padding:5px 10px;font-size:12.5px;border-radius:6px;background:transparent;border:1px solid transparent;color:var(--muted)}
.tab.active{background:#fff;border-color:var(--line);color:var(--ink)}
label.field{display:block;font-size:12px;font-weight:700;color:var(--muted);margin:10px 0 4px}
input[type=text],input[type=password],select,textarea.editor{width:100%;border:1px solid #cfc2af;border-radius:8px;padding:8px 10px;font:inherit;font-size:13px;background:#fff}
textarea.editor{min-height:66px;resize:vertical}
.rule-row{display:flex;gap:6px;align-items:center;margin-bottom:6px}
.rule-row .rid{width:54px;flex:none;text-align:center;font-weight:700}
.run-out{margin-top:10px;padding:10px;border-radius:8px;background:#27221e;color:#f5efe6;font-family:ui-monospace,Menlo,monospace;font-size:12.5px;white-space:pre-wrap;min-height:90px}
details.raw-log{margin-top:12px;font-size:12px;color:var(--muted)}
details.raw-log pre{white-space:pre-wrap;background:#f5efe6;padding:8px;border-radius:8px;border:1px solid var(--line);max-height:180px;overflow:auto}

/* 모달 */
.modal-bg{position:fixed;inset:0;background:rgba(0,0,0,.45);display:none;align-items:center;justify-content:center;padding:16px;z-index:50}
.modal-bg.open{display:flex}
.modal{background:#fff;border-radius:12px;max-width:440px;width:100%;padding:18px;box-shadow:0 12px 32px rgba(0,0,0,.22)}
.modal h3{margin:0 0 8px}
.modal-actions{margin-top:14px;display:flex;justify-content:flex-end;gap:8px}
.toast{position:fixed;bottom:18px;left:50%;transform:translateX(-50%);background:#2b241f;color:#fff;padding:10px 16px;border-radius:99px;font-size:13px;display:none;z-index:60}
</style>
</head>
<body>
<header>
  <div class="brand">
    <h1>Blockkit 공방</h1>
    <span class="badge" id="projectBadge">불러오는 중...</span>
  </div>
  <div class="toolbar">
    <button type="button" class="ghost" id="btnWatch" aria-pressed="true">실시간 감시 켜짐</button>
    <button class="ghost" id="btnAiConfig">AI 모델 설정</button>
    <button class="ghost" id="btnUndo">직전으로 되돌리기</button>
    <button class="ghost" id="btnCheck">다시 점검하기</button>
  </div>
</header>

<div class="workspace">
  <section class="col">
    <div class="col-head">
      <h2>AI 도우미</h2>
      <span style="font-size:12px;color:var(--muted)" id="aiProviderBadge">Claude</span>
    </div>
    <div class="quick-prompts">
      <button class="quick-chip" data-prompt="더치페이 정산 계산기를 만들어 줘. 총액과 인원수를 넣으면 각자 낼 돈을 알려주게 해 줘.">더치페이 계산기 만들기</button>
      <button class="quick-chip" data-prompt="현재 프로젝트의 약속 카드와 블록들이 어떤 일을 하는지 쉽게 설명해 줘.">지금 구조 설명해 줘</button>
    </div>
    <div class="col-body chat-log" id="chatLog">
      <div class="msg bot">안녕하세요! 어떤 프로그램을 만들고 싶으신가요?
원하는 동작을 편하게 말씀하시거나, 가운데 아래 '부품 서랍'에서 부품을 먼저 골라 넣을 수 있어요.</div>
    </div>
    <form class="chat-form" id="chatForm">
      <textarea id="chatInput" placeholder="예: 4명이서 48,000원 정산하는 계산기 만들어 줘"></textarea>
      <button type="submit" class="primary" id="btnSend">보내기</button>
    </form>
  </section>

  <section class="col">
    <div class="col-head">
      <h2>내 프로그램 벽돌집</h2>
      <span style="font-size:12px;color:var(--muted)" id="snapBadge">저장 기록 0개</span>
    </div>
    <div class="col-body">
      <div class="status-banner" id="statusBanner">
        <div>
          <h3 id="statusTitle">점검 중...</h3>
          <p id="statusDesc">잠시만 기다려 주세요.</p>
        </div>
      </div>
      <div class="gate-strip" id="gateStrip"></div>
      <div class="house-stage" id="houseStage"></div>

      <div class="drawer-box">
        <h3>부품 서랍 (클릭해서 바로 추가)</h3>
        <div class="catalog-grid" id="catalogGrid"></div>
      </div>

      <details class="raw-log">
        <summary>자세히 보기 (점검 기록 원문)</summary>
        <pre id="rawCheckOut"></pre>
      </details>
    </div>
  </section>

  <section class="col">
    <div class="col-head">
      <div class="tabs">
        <button class="tab active" data-tab="card">약속 카드</button>
        <button class="tab" data-tab="run">실행해 보기</button>
        <button class="tab" data-tab="history">되돌리기 기록</button>
        <button class="tab" data-tab="harness">하네스 세팅</button>
      </div>
    </div>
    <div class="col-body">
      <div id="panelCard">
        <p style="margin:0 0 8px;font-size:12.5px;color:var(--muted)">벽돌집에서 블록이나 창문을 누르면 약속을 보고 고칠 수 있어요.</p>
        <label class="field">선택된 부품</label>
        <select id="unitSelect"></select>
        <label class="field">하는 일</label>
        <textarea class="editor" id="cardDoing"></textarea>
        <label class="field">받는 값 (입력)</label>
        <input type="text" id="cardInput">
        <label class="field">내보내는 값 (출력)</label>
        <input type="text" id="cardOutput">
        <label class="field">지켜야 할 약속 (금지 사항)</label>
        <div id="rulesList"></div>
        <div style="display:flex;gap:8px;margin-top:10px">
          <button type="button" class="soft" id="btnAddRule">+ 약속 추가</button>
          <button type="button" class="primary" id="btnSaveCard" style="flex:1">약속 저장 & 점검</button>
        </div>
      </div>

      <div id="panelRun" style="display:none">
        <p style="margin:0 0 8px;font-size:12.5px;color:var(--muted)">터미널 없이 여기서 바로 프로그램을 돌려볼 수 있어요.</p>
        <label class="field">실행할 때 넘길 값 (띄어쓰기로 구분)</label>
        <input type="text" id="runArgs" placeholder="예: 하늘">
        <label class="field">프로그램이 물어볼 때 넣을 입력</label>
        <textarea class="editor" id="runStdin" placeholder="필요할 때만 적으세요"></textarea>
        <button type="button" class="primary" id="btnRunApp" style="width:100%;margin-top:10px">프로그램 실행하기</button>
        <div class="run-out" id="runOut">아직 실행하지 않았습니다.</div>
      </div>

      <div id="panelHistory" style="display:none">
        <p style="margin:0 0 8px;font-size:12.5px;color:var(--muted)">고치기 전 상태로 언제든 돌아갈 수 있어요.</p>
        <div id="snapshotList"></div>
      </div>

      <div id="panelHarness" style="display:none">
        <p style="margin:0 0 8px;font-size:12.5px;color:var(--muted)">Antigravity, Claude Code, Codex, Hermes 같은 외부 도구에서 이 프로젝트를 열어 쓸 때 필요한 안전장치(훅·지킴이)를 한 번에 맞춥니다.</p>
        <div id="harnessList"></div>
      </div>
    </div>
  </section>
</div>

<div class="modal-bg" id="aiModal">
  <div class="modal">
    <h3>AI 모델 연결 설정</h3>
    <p style="margin:0 0 10px;font-size:12.5px;color:var(--muted)">입력한 키는 이 브라우저 화면에서만 임시로 쓰이며 파일에 저장되지 않습니다.</p>
    <div style="margin:0 0 10px;padding:8px 10px;border-radius:8px;background:#faf6ef;border:1px solid var(--line);font-size:12px;display:flex;align-items:center;justify-content:space-between;gap:8px">
      <span>외부 하네스(Antigravity·Claude Code·Codex·Hermes)로 쓰고 싶다면</span>
      <button type="button" class="soft" id="btnGoHarness" style="padding:5px 9px;font-size:12px;white-space:nowrap">하네스 세팅 보기</button>
    </div>
    <label class="field">AI 종류</label>
    <select id="cfgProvider">
      <option value="anthropic">Claude (Anthropic)</option>
      <option value="gemini">Gemini (Google)</option>
      <option value="openai">ChatGPT (OpenAI)</option>
      <option value="ollama">내 컴퓨터 모델 (Ollama)</option>
    </select>
    <label class="field">모델 이름 (비우면 기본 모델)</label>
    <input type="text" id="cfgModel" placeholder="예: claude-sonnet-4-20250514">
    <div id="apiKeyGroup">
      <label class="field">API 키 <span id="envKeyHint" style="font-weight:400"></span></label>
      <input type="password" id="cfgApiKey" placeholder="환경 변수에 이미 있으면 비워도 됩니다">
    </div>
    <div id="ollamaGroup" style="display:none">
      <label class="field">Ollama 주소</label>
      <input type="text" id="cfgOllamaUrl" value="http://127.0.0.1:11434">
    </div>
    <div class="modal-actions">
      <button type="button" class="soft" id="btnCloseModal">닫기</button>
      <button type="button" class="primary" id="btnSaveModal">적용</button>
    </div>
  </div>
</div>

<div class="toast" id="toast"></div>

<script>
const appState = {
  data: null,
  selectedRel: '',
  cardDirty: false,
  cardRevision: 0,
  history: [],
  ai: { provider: 'anthropic', model: '', api_keys: {anthropic:'', gemini:'', openai:''}, ollama_url: 'http://127.0.0.1:11434' }
};

function esc(s){return String(s||'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))}
function toast(msg){const el=document.getElementById('toast');el.textContent=msg;el.style.display='block';clearTimeout(window._tt);window._tt=setTimeout(()=>el.style.display='none',2800)}

async function api(path, body){
  const opt = body === undefined ? {method:'GET'} : {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)};
  const res = await fetch(path, opt);
  const json = await res.json();
  if(!json.ok || json.error === true){
    throw new Error(json.reply || (typeof json.error === 'string' && json.error) || '요청 처리에 실패했습니다.');
  }
  return json;
}

function renderState(data){
  appState.data = data;
  document.getElementById('projectBadge').textContent = data.project_name || 'blockkit';
  document.getElementById('snapBadge').textContent = '저장 기록 ' + (data.snapshots||[]).length + '개';
  const chk = data.check || {};
  const banner = document.getElementById('statusBanner');
  banner.className = 'status-banner ' + (chk.status || 'fail');
  const titleMap = {pass:'집이 튼튼하게 완성됐어요!', skip:'완성 직전이에요 (온라인 최종 확인만 남음)', fail:'고쳐야 할 벽돌이 있어요'};
  document.getElementById('statusTitle').textContent = titleMap[chk.status] || '상태 확인';
  document.getElementById('statusDesc').textContent = chk.summary || '';
  document.getElementById('rawCheckOut').textContent = chk.raw_output || '';

  const strip = document.getElementById('gateStrip');
  strip.innerHTML = (chk.gates||[]).map(g=>`<span class="gate-pill ${esc(g.status)}" title="${esc(g.detail)}">${esc(g.icon)} ${esc(g.name)}</span>`).join('');

  renderCatalog(data.catalog||[]);
  renderUnitSelect(data.units||[]);
  renderSnapshots(data.snapshots||[]);
  renderHarnesses(data.harnesses||[]);
  updateAiBadge();
}

function renderHouse(units, chk){
  const isDone = chk.status === 'pass';
  const isFail = chk.status === 'fail';
  const roofSvg = isDone
    ? `<svg class="roof-svg" viewBox="0 0 100 30" preserveAspectRatio="none"><polygon points="50,1 99,29 1,29" fill="#7a3b2a" stroke="#552618" stroke-width="2"/><line x1="25" y1="15" x2="75" y2="15" stroke="#5a2a1d" stroke-width="1.5"/></svg>`
    : chk.status === 'skip'
      ? `<svg class="roof-svg" viewBox="0 0 100 30" preserveAspectRatio="none"><polyline points="1,29 50,1 99,29" fill="none" stroke="#c9a66b" stroke-width="3"/><line x1="1" y1="29" x2="99" y2="29" stroke="#c9a66b" stroke-width="2"/></svg>`
      : `<svg class="roof-svg" viewBox="0 0 100 30" preserveAspectRatio="none"><polyline points="1,29 50,1 99,29" fill="none" stroke="#b9b0a3" stroke-width="2" stroke-dasharray="4 3"/></svg>`;
  const chimney = isDone ? `<div class="chimney"><div class="smoke s1"></div><div class="smoke s2"></div></div>` : '';
  const scaffolds = isFail ? `<div class="scaffold left"></div><div class="scaffold right"></div>` : '';

  const cols = units.map(u=>{
    const sel = appState.selectedRel === u.rel ? 'selected' : '';
    const kindCls = u.kind === 'doors' ? 'door' : 'block';
    const label = (u.kind === 'doors' ? '창문 · ' : '벽돌 · ') + u.name;
    const bricks = (u.forbidden||[]).map(r=>`<span class="rbrick" title="${esc(r.text)}">${esc(r.id)}</span>`).join('');
    return `<div class="unit-col ${kindCls} ${sel}" data-rel="${esc(u.rel)}"><div class="unit-tag">${esc(label)}</div><div class="rule-bricks">${bricks}</div></div>`;
  }).join('');

  document.getElementById('houseStage').innerHTML = `
    <div class="site ${isDone?'done':''}">
      ${scaffolds}
      <div class="roof-wrap">${chimney}${roofSvg}</div>
      <div class="walls">${cols}</div>
      <div class="base-bar ${isFail?'fail':''}">조립 기초 (app)</div>
      <div class="ground"></div>
    </div>`;

  document.querySelectorAll('.unit-col').forEach(el=>{
    el.onclick = ()=>selectUnit(el.dataset.rel);
  });
}

function renderCatalog(items){
  document.getElementById('catalogGrid').innerHTML = items.map(it=>`
    <div class="cat-card">
      <div>
        <h4>${esc(it.title)}</h4>
        <p>${esc(it.description)}</p>
      </div>
      <button class="${it.installed?'soft':'primary'}" data-cat="${esc(it.id)}" ${it.installed?'disabled':''}>${it.installed?'이미 들어 있음':'프로젝트에 넣기'}</button>
    </div>`).join('');
  document.querySelectorAll('[data-cat]').forEach(btn=>{
    btn.onclick = async ()=>{
      btn.disabled = true;
      try{
        const res = await api('/api/catalog/add', {id: btn.dataset.cat});
        renderState(res.state);
        toast(res.added + ' 부품을 넣었습니다.');
      }catch(e){ toast(e.message); btn.disabled = false; }
    };
  });
}

function renderUnitSelect(units){
  const sel = document.getElementById('unitSelect');
  sel.innerHTML = units.map(u=>`<option value="${esc(u.rel)}">${esc(u.kind==='doors'?'창문':'벽돌')}: ${esc(u.name)}</option>`).join('');
  const selected = units.find(u=>u.rel === appState.selectedRel) || units[0];
  selectUnit(selected?.rel || '');
}

function selectUnit(rel){
  if(rel !== appState.selectedRel){
    appState.selectedRel = rel;
    appState.cardDirty = false;
    appState.cardRevision++;
  }
  document.getElementById('unitSelect').value = rel;
  if(!appState.cardDirty) loadCardEditor(rel);
  renderHouse(appState.data.units||[], appState.data.check||{});
}

function loadCardEditor(rel){
  const unit = (appState.data?.units||[]).find(u=>u.rel === rel);
  for(const id of ['cardDoing', 'cardInput', 'cardOutput', 'btnAddRule', 'btnSaveCard']){
    document.getElementById(id).disabled = !unit;
  }
  document.getElementById('cardDoing').value = unit?.doing || '';
  document.getElementById('cardInput').value = unit?.input || '';
  document.getElementById('cardOutput').value = unit?.output || '';
  const list = document.getElementById('rulesList');
  list.innerHTML = '';
  if(!unit) return;
  const rules = (unit.forbidden && unit.forbidden.length) ? unit.forbidden : [{id:'N1', text:''}];
  rules.forEach(r=>addRuleRow(r.id, r.text));
}

function addRuleRow(id, text){
  const list = document.getElementById('rulesList');
  const row = document.createElement('div');
  row.className = 'rule-row';
  row.innerHTML = `<input type="text" class="rid" value="${esc(id)}"><input type="text" class="rtxt" value="${esc(text)}" placeholder="지켜야 할 약속을 적으세요">`;
  list.appendChild(row);
}

function renderSnapshots(snaps){
  const box = document.getElementById('snapshotList');
  if(!snaps.length){ box.innerHTML = '<p style="font-size:13px;color:var(--muted)">아직 저장된 기록이 없습니다.</p>'; return; }
  box.innerHTML = snaps.map(s=>`
    <div style="display:flex;justify-content:space-between;align-items:center;padding:8px 0;border-bottom:1px solid var(--line);gap:8px">
      <div><div style="font-size:13px;font-weight:600">${esc(s.label)}</div><div style="font-size:11.5px;color:var(--muted)">${esc(s.id)}</div></div>
      <button class="soft" data-snap="${esc(s.id)}">이때로 되돌리기</button>
    </div>`).join('');
  box.querySelectorAll('[data-snap]').forEach(b=>{
    b.onclick = async ()=>{
      try{ const res = await api('/api/undo', {id: b.dataset.snap}); renderState(res.state); toast('이전 상태로 되돌렸습니다.'); }
      catch(e){ toast(e.message); }
    };
  });
}

function renderHarnesses(items){
  const box = document.getElementById('harnessList');
  if(!items.length){ box.innerHTML = ''; return; }
  const labelMap = {ready:'세팅 완료', missing:'설정 없음', modified:'내용 다름', manual:'직접 복사'};
  const clsMap = {ready:'ok', missing:'fail', modified:'skip', manual:'skip'};
  box.innerHTML = items.map(h=>{
    const actionBtn = h.can_apply
      ? `<button class="${h.status==='ready'?'soft':'primary'}" data-happly="${esc(h.id)}">${h.status==='ready'?'표준 세팅 다시 적용':'세팅 적용'}</button>`
      : `<button class="soft" data-hcopy="${esc(h.id)}">설정 복사</button>`;
    const pre = h.can_apply ? '' : `<pre style="margin:6px 0 0;padding:8px;background:#f5efe6;border:1px solid var(--line);border-radius:6px;font-size:11px;overflow:auto">${esc(h.snippet)}</pre>`;
    return `<div style="border:1px solid var(--line);border-radius:10px;padding:10px;margin-bottom:8px;background:#faf6ef">
      <div style="display:flex;justify-content:space-between;align-items:center;gap:8px">
        <strong style="font-size:13.5px">${esc(h.name)}</strong>
        <span class="gate-pill ${clsMap[h.status]||'skip'}">${labelMap[h.status]||esc(h.status)}</span>
      </div>
      <div style="font-size:11.5px;color:var(--muted);margin-top:3px">위치: ${esc(h.file)}</div>
      <p style="margin:6px 0 8px;font-size:12.5px;line-height:1.4">${esc(h.guide)}</p>
      ${pre}
      <div style="margin-top:8px">${actionBtn}</div>
    </div>`;
  }).join('');
  box.querySelectorAll('[data-happly]').forEach(b=>{
    b.onclick = async ()=>{
      b.disabled = true;
      try{
        const res = await api('/api/harness/setup', {id: b.dataset.happly});
        renderState(res.state);
        toast(res.harness + ' 세팅을 적용했습니다.');
      }catch(e){ toast(e.message); b.disabled = false; }
    };
  });
  box.querySelectorAll('[data-hcopy]').forEach(b=>{
    b.onclick = async ()=>{
      const item = (appState.data?.harnesses||[]).find(x=>x.id === b.dataset.hcopy);
      if(!item) return;
      try{ await navigator.clipboard.writeText(item.snippet); toast('설정을 클립보드에 복사했습니다.'); }
      catch(_){ toast('클립보드 복사에 실패했습니다. 아래 내용을 직접 복사해 주세요.'); }
    };
  });
}

function updateAiBadge(){
  const names = {anthropic:'Claude', gemini:'Gemini', openai:'OpenAI', ollama:'Ollama'};
  document.getElementById('aiProviderBadge').textContent = names[appState.ai.provider] || appState.ai.provider;
  const envKeys = appState.data?.env_keys || {};
  const editingProvider = document.getElementById('cfgProvider').value;
  document.getElementById('envKeyHint').textContent = envKeys[editingProvider] ? '(환경 변수에 키 있음)' : '(키 필요)';
}

function appendMsg(role, text, proposals){
  const log = document.getElementById('chatLog');
  const div = document.createElement('div');
  div.className = 'msg ' + (role === 'user' ? 'user' : 'bot');
  div.textContent = text;
  if(proposals && proposals.length){
    proposals.forEach(p=>{
      const card = document.createElement('div');
      card.className = 'proposal-card';
      const rules = (p.forbidden||[]).map(r=>`<li>[${esc(r.id)}] ${esc(r.text)}</li>`).join('');
      card.innerHTML = `<h4>약속 카드 제안: ${esc(p.unit_rel)}</h4><div style="font-size:12.5px">${esc(p.doing)}</div><ul>${rules}</ul><button class="okbtn">이 약속 승인하고 저장</button>`;
      card.querySelector('button').onclick = async (ev)=>{
        ev.target.disabled = true;
        try{
          const res = await api('/api/proposal/apply', {unit_rel:p.unit_rel, raw_card:p.raw_card});
          renderState(res.state);
          ev.target.textContent = '승인 완료';
          toast('약속 카드를 저장했습니다.');
        }catch(e){ toast(e.message); ev.target.disabled = false; }
      };
      div.appendChild(card);
    });
  }
  log.appendChild(div);
  log.scrollTop = log.scrollHeight;
}

function markCardDirty(){
  appState.cardDirty = true;
  appState.cardRevision++;
}
for(const id of ['cardDoing', 'cardInput', 'cardOutput', 'rulesList']){
  document.getElementById(id).addEventListener('input', markCardDirty);
}
document.getElementById('unitSelect').onchange = e=>selectUnit(e.target.value);
document.getElementById('btnAddRule').onclick = ()=>{
  const count = document.querySelectorAll('#rulesList .rule-row').length + 1;
  addRuleRow('N' + count, '');
  markCardDirty();
};
document.getElementById('btnSaveCard').onclick = async ()=>{
  const submittedRevision = appState.cardRevision;
  const forbidden = Array.from(document.querySelectorAll('#rulesList .rule-row')).map(row=>({
    id: row.querySelector('.rid').value.trim() || 'N1',
    text: row.querySelector('.rtxt').value.trim()
  })).filter(r=>r.text);
  try{
    const res = await api('/api/card/save', {
      unit_rel: appState.selectedRel,
      doing: document.getElementById('cardDoing').value,
      input: document.getElementById('cardInput').value,
      output: document.getElementById('cardOutput').value,
      forbidden
    });
    if(submittedRevision === appState.cardRevision) appState.cardDirty = false;
    renderState(res.state);
    toast('약속을 저장하고 다시 점검했습니다.');
  }catch(e){ toast(e.message); }
};

document.getElementById('btnCheck').onclick = async ()=>{
  toast('점검하는 중...');
  try{ const res = await api('/api/check', {offline:true}); renderState(res.state); toast('점검이 끝났습니다.'); }
  catch(e){ toast(e.message); }
};

document.getElementById('btnUndo').onclick = async ()=>{
  try{ const res = await api('/api/undo', {}); renderState(res.state); toast('직전 상태로 되돌렸습니다.'); }
  catch(e){ toast(e.message); }
};

document.getElementById('btnRunApp').onclick = async ()=>{
  const rawArgs = document.getElementById('runArgs').value.trim();
  const args = rawArgs ? rawArgs.split(/\s+/) : [];
  const stdin = document.getElementById('runStdin').value;
  const out = document.getElementById('runOut');
  out.textContent = '실행 중...';
  try{
    const res = await api('/api/run', {args, stdin});
    const r = res.result;
    out.textContent = `[종료 코드: ${r.exit_code}]\n` + (r.stdout || '') + (r.stderr ? `\n[오류]\n${r.stderr}` : '');
  }catch(e){ out.textContent = e.message; }
};

function switchTab(name){
  document.querySelectorAll('.tab').forEach(x=>x.classList.toggle('active', x.dataset.tab===name));
  document.getElementById('panelCard').style.display = name==='card'?'block':'none';
  document.getElementById('panelRun').style.display = name==='run'?'block':'none';
  document.getElementById('panelHistory').style.display = name==='history'?'block':'none';
  document.getElementById('panelHarness').style.display = name==='harness'?'block':'none';
}

document.querySelectorAll('.tab').forEach(t=>{
  t.onclick = ()=> switchTab(t.dataset.tab);
});

document.getElementById('btnGoHarness').onclick = ()=>{
  document.getElementById('aiModal').classList.remove('open');
  switchTab('harness');
};

document.querySelectorAll('.quick-chip').forEach(c=>{
  c.onclick = ()=>{ document.getElementById('chatInput').value = c.dataset.prompt; };
});

document.getElementById('chatForm').onsubmit = async e=>{
  e.preventDefault();
  const inp = document.getElementById('chatInput');
  const msg = inp.value.trim();
  if(!msg) return;
  inp.value = '';
  appendMsg('user', msg);
  const btn = document.getElementById('btnSend');
  btn.disabled = true;
  try{
    const res = await api('/api/chat', {
      provider: appState.ai.provider,
      model: appState.ai.model,
      api_key: appState.ai.api_keys[appState.ai.provider] || '',
      ollama_url: appState.ai.ollama_url,
      message: msg,
      history: appState.history.slice(-8)
    });
    appState.history.push({role:'user', text:msg}, {role:'assistant', text:res.reply});
    appendMsg('bot', res.reply, res.card_proposals);
    renderState(res.state);
  }catch(err){
    appendMsg('bot', err.message);
  }finally{ btn.disabled = false; }
};

const modal = document.getElementById('aiModal');
document.getElementById('btnAiConfig').onclick = ()=>{
  document.getElementById('cfgProvider').value = appState.ai.provider;
  document.getElementById('cfgModel').value = appState.ai.model;
  document.getElementById('cfgOllamaUrl').value = appState.ai.ollama_url;
  showProviderFields(appState.ai.provider);
  modal.classList.add('open');
};
document.getElementById('btnCloseModal').onclick = ()=> modal.classList.remove('open');
function showProviderFields(provider){
  const isOllama = provider === 'ollama';
  document.getElementById('cfgApiKey').value = appState.ai.api_keys[provider] || '';
  document.getElementById('apiKeyGroup').style.display = isOllama ? 'none' : 'block';
  document.getElementById('ollamaGroup').style.display = isOllama ? 'block' : 'none';
  updateAiBadge();
}
document.getElementById('cfgProvider').onchange = e=>showProviderFields(e.target.value);
document.getElementById('btnSaveModal').onclick = ()=>{
  appState.ai.provider = document.getElementById('cfgProvider').value;
  appState.ai.model = document.getElementById('cfgModel').value.trim();
  if(appState.ai.provider !== 'ollama'){
    appState.ai.api_keys[appState.ai.provider] = document.getElementById('cfgApiKey').value.trim();
  }
  appState.ai.ollama_url = document.getElementById('cfgOllamaUrl').value.trim();
  updateAiBadge();
  modal.classList.remove('open');
  toast('AI 모델 설정을 적용했습니다.');
};

let liveWatch = true;
let watchGeneration = 0;
let watchBusy = false;
const watchButton = document.getElementById('btnWatch');
watchButton.onclick = ()=>{
  liveWatch = !liveWatch;
  watchGeneration++;
  watchButton.textContent = liveWatch ? '실시간 감시 켜짐' : '실시간 감시 꺼짐';
  watchButton.setAttribute('aria-pressed', String(liveWatch));
  watchButton.title = '';
};

async function pollWatch(){
  if(!liveWatch || watchBusy) return;
  watchBusy = true;
  const generation = watchGeneration;
  const rendered = appState.data;
  const stillCurrent = ()=>generation === watchGeneration && rendered === appState.data;
  try{
    const watch = await api('/api/watch');
    if(!stillCurrent()) return;
    watchButton.title = '';
    if(watch.fingerprint === rendered?.fingerprint) return;
    const res = await api('/api/state');
    if(stillCurrent()) renderState(res.state);
  }catch(e){
    if(stillCurrent()) watchButton.title = e.message;
  }finally{ watchBusy = false; }
}

api('/api/state').then(res=>renderState(res.state)).catch(e=>toast(e.message))
  .finally(()=>setInterval(pollWatch, 3000));
</script>
</body>
</html>
"###;
