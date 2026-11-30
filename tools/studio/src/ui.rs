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
button:disabled{opacity:.55;cursor:not-allowed}

.workspace{flex:1;min-height:0;display:grid;grid-template-columns:1fr 400px;gap:12px;padding:12px}
@media(max-width:800px){body{height:auto;min-height:100vh}.workspace{grid-template-columns:1fr}}
.col{min-width:0;background:var(--panel);border:1px solid var(--line);border-radius:12px;display:flex;flex-direction:column;min-height:0;overflow:hidden;box-shadow:0 2px 8px rgba(43,36,31,.05)}
.col-head{padding:12px 14px;border-bottom:1px solid var(--line);display:flex;align-items:center;justify-content:space-between;gap:8px;background:#faf6ef}
.col-head h2{margin:0;font-size:15px}
.col-body{flex:1;min-height:0;overflow-y:auto;padding:14px}
.notice{padding:8px 12px;background:#faf2dc;color:#634b19;border:1px solid #e4cd8d;border-radius:8px;font-size:13px}
#connectionBanner{margin:10px 12px 0}
#draftNotice{margin-top:8px}
#draftNotice button{padding:4px 8px;margin-left:4px}

/* 점검 결과 */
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

/* 아키텍처 지도 */
.arch-controls{display:flex;align-items:end;gap:8px;flex-wrap:wrap;margin:18px 0 10px}
.arch-controls label{display:grid;gap:4px;font-size:12px;font-weight:600;color:var(--muted);min-width:0}
.arch-controls .search-field{flex:1 1 150px}
.arch-controls input,.arch-controls select{border:1px solid var(--line);border-radius:7px;padding:7px 9px;background:#fff;color:var(--ink);font:inherit;font-size:13px;height:34px}
.arch-controls button{font-size:12px;padding:7px 9px;height:34px}
.arch-map{position:relative;isolation:isolate;padding:14px 14px 14px var(--arch-gutter,30px);border-radius:10px;border:1px solid var(--line);background-color:#f6f3ed;background-image:radial-gradient(#d5cfc3 .7px,transparent .7px);background-size:12px 12px}
.arch-edges{position:absolute;inset:0;width:100%;height:100%;z-index:-1;pointer-events:none}
.arch-edge{fill:none;stroke:var(--wire);stroke-width:1.5;stroke-linejoin:round;stroke-linecap:round}
.arch-edge.active{stroke:var(--accent);stroke-width:2.5}
.arch-map h3{margin:0 0 8px;font-size:13px}
.arch-map .zones-title{margin:24px 0 8px}
.arch-nodes{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(150px,100%),1fr));gap:24px 8px}
.arch-node{display:flex;flex-direction:column;align-items:flex-start;gap:4px;min-width:0;padding:8px 10px;background:var(--panel);color:var(--ink);border:1px solid #b8ad9b;border-radius:8px;text-align:left;overflow-wrap:anywhere}
.arch-node.flow{background:#e8eef1;border-color:#9badb8}
.arch-node:hover,.arch-node.neighbor{border-color:var(--accent);background:#edf5fb}
.arch-node.selected{outline:2px solid var(--accent);outline-offset:1px;background:#e0edf7}
.arch-node.has-issue{border:2px solid var(--fail)}
.arch-node:focus-visible,.group-toggle:focus-visible{outline:3px solid #1659a0;outline-offset:3px}
.arch-name{font:600 13px ui-monospace,Menlo,monospace}
.arch-doing,.arch-empty{font-size:12px;font-weight:400;color:var(--muted)}
.arch-doing{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
.arch-rules{display:flex;flex-wrap:wrap;gap:4px}
.arch-rule,.arch-issue{display:inline-block;border-radius:4px;padding:2px 5px;font-size:11px;font-weight:700}
.arch-rule{background:#eee9df;color:#574c42}
.arch-rule.fail,.arch-issue{background:#fbe4df;color:#992811}
.arch-group{margin-top:10px;padding:9px;border:1px solid #d6cec0;border-radius:8px}
.group-toggle{display:flex;align-items:center;gap:8px;background:#f6f3ed;color:var(--ink);padding:3px 6px;text-align:left;font-size:13px;overflow-wrap:anywhere}
.group-toggle:before{content:"▾";color:var(--muted)}
.group-toggle[aria-expanded=false]:before{content:"▸"}
.group-count{font-size:11px;color:var(--muted);font-weight:500;white-space:nowrap}
.arch-role{margin:10px 0 0}
.arch-role h4{display:inline-block;background:#f6f3ed;margin:0 0 14px;font-size:12px;color:var(--muted)}
.arch-empty{margin:6px 0}

.drawer-box{margin-top:16px}
.drawer-box h3{margin:0 0 8px;font-size:14px}
.new-unit-fields{display:flex;flex-wrap:wrap;gap:6px;min-width:0;margin:0 0 10px;padding:8px;border:1px solid var(--line);border-radius:8px}
.new-unit-fields legend{font-size:13px;font-weight:700}
.new-unit-fields input,.new-unit-fields select{flex:1 1 13em;min-width:0}
.catalog-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(200px,1fr));gap:8px}
.cat-card{border:1px solid var(--line);border-radius:10px;padding:10px;background:#faf6ef;display:flex;flex-direction:column;justify-content:space-between;gap:8px}
.cat-card h4{margin:0;font-size:13.5px}
.cat-card p{margin:4px 0 0;font-size:12px;color:var(--muted);line-height:1.4}

/* 오른쪽 패널 */
.tabs{display:flex;flex-wrap:wrap;gap:6px}
.tab{padding:5px 10px;font-size:12.5px;border-radius:6px;background:transparent;border:1px solid transparent;color:var(--muted)}
.tab.active{background:#fff;border-color:var(--line);color:var(--ink)}
label.field{display:block;font-size:12px;font-weight:700;color:var(--muted);margin:10px 0 4px}
input[type=text],select,textarea.editor{width:100%;border:1px solid #cfc2af;border-radius:8px;padding:8px 10px;font:inherit;font-size:13px;background:#fff}
textarea.editor{min-height:66px;resize:vertical}
.rule-row{display:flex;gap:6px;align-items:center;margin-bottom:6px}
.rule-row .rid{width:54px;flex:none;text-align:center;font-weight:700}
.rule-row.failed .rid{color:#93230f;background:#fde9e4;border-color:var(--fail)}
.metadata-fields{display:grid;grid-template-columns:1fr 1fr;gap:8px}
.metadata-fields label{min-width:0}
.tool-card{margin:14px 0;padding:12px;border:1px solid var(--line);border-radius:10px;background:#faf6ef}
.tool-card h3{margin:0 0 8px;font-size:14px}
.tool-card button,.editor-actions button{margin-top:8px}
.scenario-row{display:flex;align-items:center;gap:6px;border-top:1px solid var(--line);padding:6px 0}
.scenario-row span{flex:1;min-width:0;overflow-wrap:anywhere}
.scenario-row button{flex:none;margin:0}
#scenarioList{margin-top:10px;font-size:13px}
#copyDialog{width:min(520px,94vw);border:1px solid var(--line);border-radius:12px;background:var(--panel)}
#copyDialog textarea{height:220px}
.run-out{margin-top:10px;padding:10px;border-radius:8px;background:#27221e;color:#f5efe6;font-family:ui-monospace,Menlo,monospace;font-size:12.5px;white-space:pre-wrap;min-height:90px}
details.raw-log{margin-top:12px;font-size:12px;color:var(--muted)}
details.raw-log pre{white-space:pre-wrap;background:#f5efe6;padding:8px;border-radius:8px;border:1px solid var(--line);max-height:180px;overflow:auto}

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
    <button class="ghost" id="btnUndo">직전으로 되돌리기</button>
    <button class="ghost" id="btnCheck">다시 점검하기</button>
  </div>
</header>
<div id="connectionBanner" class="notice" role="status" hidden>서버 연결이 끊겼습니다. 작성 중인 내용은 브라우저에 안전하게 임시 보관 중이며, 서버가 돌아오면 자동으로 다시 연결됩니다.</div>

<div class="workspace">
  <section class="col">
    <div class="col-head">
      <h2>아키텍처 지도</h2>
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
      <div class="arch-controls">
        <label class="search-field">지도 검색<input type="search" id="archSearch" placeholder="부품, 흐름, 역할, 그룹"></label>
        <label>점검 상태<select id="archStatus"><option value="">전체</option><option value="issues">문제만</option></select></label>
        <label>역할<select id="archRole"><option value="">전체</option></select></label>
        <button type="button" class="soft" id="archCollapse">모두 접기</button>
        <button type="button" class="soft" id="archExpand">모두 펼치기</button>
      </div>
      <div class="arch-map" id="archMap">
        <svg class="arch-edges" id="archEdges" aria-hidden="true"></svg>
        <div id="archContent"></div>
      </div>

      <div class="drawer-box">
        <form id="newUnitForm">
          <fieldset class="new-unit-fields" disabled>
            <legend>+ 새 부품 만들기</legend>
            <select id="newUnitKind" name="kind" aria-label="새 부품 종류">
              <option value="blocks">벽돌 (계산 블록)</option>
              <option value="doors">창문 (바깥 통로)</option>
            </select>
            <input type="text" id="newUnitName" name="name" aria-label="새 부품 이름" placeholder="영어 소문자 이름 예: tax_calc" required>
            <input type="text" id="newUnitDoing" name="doing" aria-label="새 부품이 하는 일" placeholder="하는 일 예: 세금을 계산한다">
            <input type="text" id="newUnitRole" name="role" list="unitRoles" aria-label="새 부품 역할" placeholder="역할 선택 또는 입력">
            <input type="text" id="newUnitGroup" name="group" aria-label="새 부품 그룹" placeholder="그룹 예: 공통, 정산, 인증">
            <button type="submit" class="primary" id="btnCreateUnit">추가하기</button>
          </fieldset>
        </form>
        <h3>부품 서랍</h3>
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
        <p style="margin:0 0 8px;font-size:12.5px;color:var(--muted)">지도에서 부품을 선택하면 약속 카드를 볼 수 있습니다.</p>
        <label class="field" for="unitSelect">선택된 부품</label>
        <select id="unitSelect" disabled></select>
        <div id="draftNotice" class="notice" role="status" hidden>
          <span id="draftStatus"></span>
          <button type="button" class="soft" id="btnDiscardDraft">초안 버리기</button>
        </div>
        <div class="metadata-fields">
          <div><label class="field" for="cardRole">역할</label><input type="text" id="cardRole" list="unitRoles" disabled></div>
          <div><label class="field" for="cardGroup">그룹</label><input type="text" id="cardGroup" placeholder="예: 공통, 정산, 인증" disabled></div>
        </div>
        <label class="field" for="cardDoing">하는 일</label>
        <textarea class="editor" id="cardDoing" disabled></textarea>
        <label class="field" for="cardInput">받는 값 (입력)</label>
        <textarea class="editor" id="cardInput" rows="2" disabled></textarea>
        <label class="field" for="cardOutput">내보내는 값 (출력)</label>
        <textarea class="editor" id="cardOutput" rows="2" disabled></textarea>
        <label class="field">지켜야 할 약속 (금지 사항)</label>
        <div id="rulesList"></div>
        <div style="display:flex;gap:8px;margin-top:10px">
          <button type="button" class="soft" id="btnAddRule" disabled>+ 약속 추가</button>
          <button type="button" class="primary" id="btnSaveCard" style="flex:1" disabled>약속 저장 & 점검</button>
        </div>
        <div class="editor-actions">
          <button type="button" class="soft" id="btnUnitPrompt" disabled>하네스 기능 지시서 복사</button>
          <button type="button" class="soft" id="btnRemoveUnit" disabled>이 부품 제거</button>
        </div>
      </div>

      <div id="panelRun" style="display:none">
        <p style="margin:0 0 8px;font-size:12.5px;color:var(--muted)">터미널 없이 여기서 바로 프로그램을 돌려볼 수 있어요.</p>
        <label class="field" for="runArgs">실행할 때 넘길 값 (띄어쓰기로 구분)</label>
        <input type="text" id="runArgs" placeholder="예: 하늘">
        <label class="field" for="runStdin">프로그램이 물어볼 때 넣을 입력</label>
        <textarea class="editor" id="runStdin" placeholder="필요할 때만 적으세요"></textarea>
        <button type="button" class="primary" id="btnRunApp" style="width:100%;margin-top:10px">프로그램 실행하기</button>
        <div class="run-out" id="runOut">아직 실행하지 않았습니다.</div>
        <section class="tool-card">
          <h3>실행 시나리오</h3>
          <form id="scenarioForm">
            <label class="field" for="scenarioName">시나리오 이름</label>
            <input type="text" id="scenarioName" placeholder="예: 빈 이름으로 실행" required>
            <button type="submit" class="soft" id="btnSaveScenario" disabled>현재 값으로 저장</button>
          </form>
          <div id="scenarioList"></div>
        </section>
      </div>

      <div id="panelHistory" style="display:none">
        <p style="margin:0 0 8px;font-size:12.5px;color:var(--muted)">고치기 전 상태로 언제든 돌아갈 수 있어요.</p>
        <div id="snapshotList"></div>
      </div>

      <div id="panelHarness" style="display:none">
        <form id="portingForm" class="tool-card">
          <h3>기존 프로젝트 포팅 지시서</h3>
          <label class="field" for="portLanguage">원본 언어 또는 프레임워크</label>
          <select id="portLanguage"><option>Python</option><option>TypeScript / Node.js</option><option>Swift</option><option>기존 Rust</option><option>기타</option></select>
          <label class="field" for="portSource">원본 프로젝트 경로 또는 설명</label>
          <input type="text" id="portSource" required>
          <label class="field" for="portConstraints">옮길 핵심 기능과 제약 사항</label>
          <textarea id="portConstraints" class="editor" placeholder="예: 정산 계산과 CSV 내보내기, 현재 파일 형식 유지"></textarea>
          <button type="submit" class="primary">포팅 지시서 복사</button>
        </form>
        <p style="margin:0 0 8px;font-size:12.5px;color:var(--muted)">Antigravity, Claude Code, Codex, Hermes 같은 외부 도구에서 이 프로젝트를 열어 쓸 때 필요한 안전장치(훅·지킴이)를 한 번에 맞춥니다.</p>
        <div id="harnessList"></div>
      </div>
    </div>
  </section>
</div>

<datalist id="unitRoles">
  <option value="화면·입력"></option><option value="핵심 규칙"></option><option value="저장소"></option>
  <option value="외부 연결"></option><option value="알림·자동화"></option>
</datalist>
<dialog id="copyDialog">
  <label class="field" for="copyText">클립보드에 접근할 수 없습니다. 지시서를 직접 복사해 주세요.</label>
  <textarea class="editor" id="copyText" readonly></textarea>
  <form method="dialog"><button class="soft">닫기</button></form>
</dialog>
<div class="toast" id="toast" role="status"></div>

<script>
const appState = {
  data: null,
  selectedRel: '',
  cardDirty: false,
  savingDraftKey: null
};
const memoryDrafts = new Map();
const volatileDraftNotice = '초안을 이 창에서만 보관 중입니다. 창을 닫기 전에 약속을 저장해 주세요.';

function esc(s){return String(s||'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))}
function toast(msg){const el=document.getElementById('toast');el.textContent=msg;el.style.display='block';clearTimeout(window._tt);window._tt=setTimeout(()=>el.style.display='none',2800)}

async function api(path, body){
  const opt = body === undefined ? {method:'GET'} : {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)};
  const res = await fetch(path, opt);
  const json = await res.json();
  if(!res.ok || !json.ok){
    throw new Error(json.error || '요청 처리에 실패했습니다.');
  }
  return json;
}

function renderState(data){
  const projectChanged = appState.data?.project_name !== data.project_name;
  if(projectChanged){
    activeMapId = '';
    collapsedGroups.clear();
    archSearch.value = '';
    archStatus.value = '';
    archRole.value = '';
    appState.selectedRel = '';
    appState.cardDirty = false;
  }
  appState.data = data;
  if(projectChanged) restoreNewUnitDraft();
  const previousRole = archRole.value;
  const roles = [...new Set(data.units.map(unit=>unit.role))];
  archRole.innerHTML = '<option value="">전체</option>' + roles.map(role=>`<option>${esc(role)}</option>`).join('');
  archRole.value = roles.includes(previousRole) ? previousRole : '';
  document.getElementById('projectBadge').textContent = data.project_name || 'blockkit';
  document.getElementById('snapBadge').textContent = '저장 기록 ' + (data.snapshots||[]).length + '개';
  const chk = data.check || {};
  const banner = document.getElementById('statusBanner');
  banner.className = 'status-banner ' + (chk.status || 'fail');
  const titleMap = {pass:'모든 점검을 통과했습니다', skip:'일부 점검을 마치지 못했습니다', fail:'점검에서 문제를 발견했습니다'};
  document.getElementById('statusTitle').textContent = titleMap[chk.status] || '상태 확인';
  document.getElementById('statusDesc').textContent = chk.summary || '';
  document.getElementById('rawCheckOut').textContent = chk.raw_output || '';

  const strip = document.getElementById('gateStrip');
  strip.innerHTML = (chk.gates||[]).map(g=>`<span class="gate-pill ${esc(g.status)}" title="${esc(g.detail)}">${esc(g.icon)} ${esc(g.name)}</span>`).join('');

  renderCatalog(data.catalog||[]);
  renderUnitSelect(data.units||[]);
  renderScenarios();
  renderSnapshots(data.snapshots||[]);
  renderHarnesses(data.harnesses||[]);
}

const archSearch = document.getElementById('archSearch');
const archStatus = document.getElementById('archStatus');
const archRole = document.getElementById('archRole');
const archContent = document.getElementById('archContent');
const archEdges = document.getElementById('archEdges');
const collapsedGroups = new Set();
let activeMapId = '';

function renderArchitecture(){
  if(!appState.data) return;
  const {units, architecture, check} = appState.data;
  const query = archSearch.value.trim().toLowerCase();
  const matches = text=>text.toLowerCase().includes(query);
  const issues = check.unit_issues;
  const appIssues = issues.app || [];
  const flowIssues = new Map(architecture.flows.map(flow=>[flow.id, appIssues.filter(line=>{
    const pos = line.indexOf(flow.id);
    return pos >= 0 && !/[\w./-]/.test(line.charAt(pos + flow.id.length));
  })]));
  const problemsOnly = archStatus.value === 'issues';
  const matchingFlows = architecture.flows.filter(flow=>matches(flow.id));
  const matchingFlowUnits = new Set(matchingFlows.flatMap(flow=>flow.uses));
  const eligibleUnits = units.filter(unit=>
    (!archRole.value || archRole.value === unit.role) &&
    (!problemsOnly || issues[unit.rel]?.length)
  );
  const unitMatches = new Set(eligibleUnits.filter(unit=>
    [unit.rel,unit.role,unit.group,unit.doing].some(matches)
  ).map(unit=>unit.rel));
  const visibleUnits = eligibleUnits.filter(unit=>unitMatches.has(unit.rel) || matchingFlowUnits.has(unit.rel));
  const eligibleIds = new Set(eligibleUnits.map(unit=>unit.rel));
  const visibleFlows = architecture.flows.filter(flow=>
    flow.uses.some(rel=>unitMatches.has(rel)) || (matches(flow.id) &&
      (flow.uses.some(rel=>eligibleIds.has(rel)) || (!archRole.value && (!problemsOnly || flowIssues.get(flow.id).length))))
  );
  const neighbors = new Set();
  for(const edge of architecture.edges){
    if(edge.from === activeMapId) neighbors.add(edge.to);
    if(edge.to === activeMapId) neighbors.add(edge.from);
  }
  const nodeState = id=>id === activeMapId ? 'selected' : neighbors.has(id) ? 'neighbor' : '';
  const nodeAttrs = id=>`data-node="${esc(id)}" aria-pressed="${id === activeMapId}"`;
  const empty = text=>`<p class="arch-empty">${text}</p>`;
  const issueBadge = lines=>lines.length ? `<span class="arch-issue" title="${esc(lines.join('\n'))}">문제 ${lines.length}건</span>` : '';
  const flowNodes = visibleFlows.map(flow=>{
    const problems = flowIssues.get(flow.id);
    return `<button type="button" class="arch-node flow ${nodeState(flow.id)} ${problems.length?'has-issue':''}" ${nodeAttrs(flow.id)} title="${esc(flow.id)}">
      <span class="arch-name">${esc(flow.id.slice('app/src/'.length))}</span><span class="arch-doing">연결 부품 ${flow.uses.length}개</span>${issueBadge(problems)}</button>`;
  }).join('');

  const groups = new Map();
  for(const unit of visibleUnits){
    if(!groups.has(unit.group)) groups.set(unit.group, new Map());
    const roles = groups.get(unit.group);
    if(!roles.has(unit.role)) roles.set(unit.role, []);
    roles.get(unit.role).push(unit);
  }
  function unitNode(unit){
    const problems = issues[unit.rel] || [];
    const failures = check.failed_rules[unit.rel] || [];
    const pills = unit.forbidden.map(rule=>{
      const failed = failures.includes(rule.id.toUpperCase());
      return `<span class="arch-rule ${failed?'fail':''}" title="${esc(rule.text)}">${esc(rule.id)}${failed?' 실패':''}</span>`;
    }).join('');
    return `<button type="button" class="arch-node ${nodeState(unit.rel)} ${problems.length?'has-issue':''}" ${nodeAttrs(unit.rel)}>
      <span class="arch-name">${esc(unit.rel)}</span><span class="arch-doing">${esc(unit.doing)}</span>
      <span class="arch-rules">${pills}${issueBadge(problems)}</span></button>`;
  }
  const zones = Array.from(groups, ([group, roles])=>{
    const collapsed = collapsedGroups.has(group);
    const count = Array.from(roles.values()).reduce((n, members)=>n+members.length, 0);
    const lanes = collapsed ? '' : Array.from(roles, ([role, members])=>`<div class="arch-role"><h4>${esc(role)}</h4>
      <div class="arch-nodes">${members.map(unitNode).join('')}</div></div>`).join('');
    return `<section class="arch-group"><button type="button" class="group-toggle" data-group="${esc(group)}" aria-expanded="${!collapsed}">${esc(group)} <span class="group-count">${count}개</span></button>${lanes}</section>`;
  }).join('');

  // 키보드로 선택하거나 접었을 때 새로 그린 같은 단추에 초점을 유지한다.
  const focused = archContent.contains(document.activeElement) ? document.activeElement.dataset : null;
  const gutterWidth = Math.min(92, 24 + 5 * visibleFlows.length);
  archContent.parentElement.style.setProperty('--arch-gutter', gutterWidth + 'px');
  archContent.innerHTML = `<h3>조립 흐름 (app) ${issueBadge(appIssues)}</h3>
    <div class="arch-nodes">${flowNodes || empty('표시할 조립 파일이 없습니다.')}</div>
    <h3 class="zones-title">역할별 구역</h3>${zones || empty('표시할 부품이 없습니다.')}`;
  if(focused){
    Array.from(archContent.querySelectorAll('button')).find(button=>
      focused.node ? button.dataset.node === focused.node : button.dataset.group === focused.group
    )?.focus({preventScroll:true});
  }
  drawArchitectureEdges();
}

function drawArchitectureEdges(){
  if(!appState.data) return;
  const origin = archEdges.getBoundingClientRect();
  const nodes = new Map();
  archContent.querySelectorAll('[data-node]').forEach(node=>nodes.set(node.dataset.node, node.getBoundingClientRect()));
  const lanes = new Map();
  for(const flow of appState.data.architecture.flows){
    if(nodes.has(flow.id)) lanes.set(flow.id, lanes.size);
  }
  const gutterWidth = archContent.getBoundingClientRect().left - origin.left;
  const colors = ['#827663','#748da3','#89836a','#998099','#688e82'];
  const paths = [], selectedPaths = [];
  for(const {from,to} of appState.data.architecture.edges){
    const flow = nodes.get(from), unit = nodes.get(to);
    if(!flow || !unit) continue;
    const x1 = flow.left + flow.width/2 - origin.left, y1 = flow.bottom - origin.top;
    const lane = (lanes.get(from) + 1) / (lanes.size + 1);
    const x2 = unit.left + unit.width*(0.3 + 0.4*lane) - origin.left, y2 = unit.top - origin.top;
    const selected = activeMapId === from || activeMapId === to;
    const gutter = 4 + (gutterWidth - 8)*lane;
    const sourceRail = y1 + 3 + 16*lane, targetRail = y2 - 3 - 10*lane;
    const path = `M ${x1} ${y1} V ${sourceRail} H ${gutter} V ${targetRail} H ${x2} V ${y2}`;
    const color = colors[lanes.get(from) % colors.length];
    const target = selected ? selectedPaths : paths;
    target.push(`<path class="arch-edge${selected?' active':''}" style="--wire:${color}" data-from="${esc(from)}" data-to="${esc(to)}" d="${path}"/>`);
  }
  archEdges.innerHTML = paths.concat(selectedPaths).join('');
}
if(typeof ResizeObserver === 'function') new ResizeObserver(drawArchitectureEdges).observe(archContent);
else window.addEventListener('resize', drawArchitectureEdges);

function selectFlow(flow){
  const visibleIds = new Set(Array.from(archContent.querySelectorAll('[data-node]'),node=>node.dataset.node));
  const visible = flow.uses.filter(rel=>visibleIds.has(rel));
  const candidates = visible.length ? visible : flow.uses;
  const linkedUnit = candidates.includes(appState.selectedRel) ? appState.selectedRel : candidates[0];
  selectUnit(linkedUnit || '', flow.id);
}

archContent.addEventListener('click', event=>{
  const button = event.target.closest('button');
  if(!button) return;
  if(button.hasAttribute('data-group')){
    const group = button.dataset.group;
    if(collapsedGroups.has(group)) collapsedGroups.delete(group);
    else collapsedGroups.add(group);
    renderArchitecture();
    return;
  }
  const id = button.dataset.node;
  const flow = appState.data.architecture.flows.find(flow=>flow.id === id);
  if(flow) selectFlow(flow);
  else selectUnit(id);
  switchTab('card');
});
archSearch.oninput = renderArchitecture;
archStatus.onchange = archRole.onchange = renderArchitecture;
document.getElementById('archCollapse').onclick = ()=>{
  for(const unit of appState.data?.units || []) collapsedGroups.add(unit.group);
  renderArchitecture();
};
document.getElementById('archExpand').onclick = ()=>{
  collapsedGroups.clear();
  renderArchitecture();
};

function renderCatalog(items){
  document.getElementById('catalogGrid').innerHTML = items.map(it=>`
    <div class="cat-card">
      <div>
        <h4>${esc(it.title)}</h4>
        <p>${esc(it.description)}</p>
      </div>
      ${it.installed
        ? `<button type="button" class="soft" data-cat-remove="${esc(it.id)}">프로젝트에서 빼기</button>`
        : `<button type="button" class="primary" data-cat="${esc(it.id)}">프로젝트에 넣기</button>`}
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
  document.querySelectorAll('[data-cat-remove]').forEach(btn=>{
    btn.onclick = ()=>removeUnit(btn.dataset.catRemove, btn);
  });
}

async function removeUnit(rel, button){
  if(!rel || !window.confirm(rel + ' 부품을 프로젝트에서 제거할까요?')) return;
  const key = draftKey(rel);
  button.disabled = true;
  try{
    const res = await api('/api/unit/remove', {unit_rel: rel});
    clearDraft(key);
    renderState(res.state);
    toast(rel + ' 부품을 제거했습니다.');
  }catch(e){ toast(e.message); }
  finally{ button.disabled = button.id === 'btnRemoveUnit' && !appState.selectedRel; }
}

document.getElementById('btnRemoveUnit').onclick = e=>removeUnit(appState.selectedRel, e.currentTarget);
const newUnitForm = document.getElementById('newUnitForm');
function newUnitDraftKey(){
  return 'blockkit_new_unit:' + appState.data.project_name;
}
function restoreNewUnitDraft(){
  newUnitForm.reset();
  newUnitForm.querySelector('fieldset').disabled = false;
  try{
    const draft = JSON.parse(localStorage.getItem(newUnitDraftKey()));
    for(const field of ['kind', 'name', 'doing', 'role', 'group']){
      if(typeof draft?.[field] === 'string') newUnitForm.elements.namedItem(field).value = draft[field];
    }
  }catch{}
}
newUnitForm.oninput = ()=>{
  const draft = Object.fromEntries(new FormData(newUnitForm));
  try{ localStorage.setItem(newUnitDraftKey(), JSON.stringify(draft)); }
  catch{ toast('새 부품 초안을 브라우저에 저장할 수 없습니다.'); }
};
newUnitForm.onsubmit = async e=>{
  e.preventDefault();
  const form = e.currentTarget;
  const fields = form.querySelector('fieldset');
  if(fields.disabled) return;
  const key = newUnitDraftKey();
  const values = Object.fromEntries(new FormData(form));
  fields.disabled = true;
  try{
    const res = await api('/api/unit/create', {...values, name:values.name.trim()});
    try{ localStorage.removeItem(key); }catch{}
    renderState(res.state);
    form.reset();
    toast('새 부품을 추가했습니다.');
  }catch(e){ toast(e.message); }
  finally{ fields.disabled = false; }
};

function renderUnitSelect(units){
  const sel = document.getElementById('unitSelect');
  sel.disabled = units.length === 0;
  sel.innerHTML = '<option disabled value="">연결된 부품 없음</option>' +
    units.map(u=>`<option value="${esc(u.rel)}">${esc(u.rel)}</option>`).join('');
  const flow = appState.data.architecture.flows.find(flow=>flow.id === activeMapId);
  if(flow){
    selectFlow(flow);
  }else{
    const selected = units.find(u=>u.rel === appState.selectedRel) || units[0];
    selectUnit(selected?.rel || '');
  }
}

function selectUnit(rel, nodeId=rel){
  if(rel !== appState.selectedRel){
    appState.selectedRel = rel;
    appState.cardDirty = false;
  }
  activeMapId = nodeId;
  document.getElementById('unitSelect').value = rel;
  if(!appState.cardDirty) loadCardEditor(rel);
  else refreshCardIssues(rel);
  renderArchitecture();
}

function draftKey(rel){
  return `blockkit_draft:${appState.data.project_name}:${rel}`;
}

function readDraft(key){
  if(memoryDrafts.has(key)) return memoryDrafts.get(key);
  try{
    const draft = JSON.parse(localStorage.getItem(key));
    if(draft && ['doing', 'input', 'output'].every(field=>typeof draft[field] === 'string')
        && Array.isArray(draft.forbidden)
        && draft.forbidden.every(rule=>rule && typeof rule.id === 'string' && typeof rule.text === 'string')){
      const unit = (appState.data?.units || []).find(item=>draftKey(item.rel) === key);
      return {...draft,
        role: typeof draft.role === 'string' ? draft.role : (unit?.role || ''),
        group: typeof draft.group === 'string' ? draft.group : (unit?.group || '')};
    }
  }catch{}
  return null;
}

function sameCard(left, right){
  return left && right && left.role === right.role && left.group === right.group
    && left.doing === right.doing && left.input === right.input
    && left.output === right.output && left.forbidden.length === right.forbidden.length
    && left.forbidden.every((rule, i)=>rule.id === right.forbidden[i].id && rule.text === right.forbidden[i].text);
}

function clearDraft(key, submitted){
  if(submitted){
    const current = readDraft(key);
    if(current && !sameCard(current, submitted)) return;
  }
  memoryDrafts.delete(key);
  try{
    localStorage.removeItem(key);
  }catch{ toast('브라우저에서 초안을 지울 수 없습니다.'); }
}

function readCardEditor(){
  return {
    role: document.getElementById('cardRole').value,
    group: document.getElementById('cardGroup').value,
    doing: document.getElementById('cardDoing').value,
    input: document.getElementById('cardInput').value,
    output: document.getElementById('cardOutput').value,
    forbidden: Array.from(document.querySelectorAll('#rulesList .rule-row'), row=>({
      id: row.querySelector('.rid').value,
      text: row.querySelector('.rtxt').value
    }))
  };
}

function showDraftNotice(message){
  document.getElementById('draftStatus').textContent = message;
  document.getElementById('draftNotice').hidden = !message;
}

function loadCardEditor(rel){
  const unit = (appState.data?.units||[]).find(u=>u.rel === rel);
  const key = unit ? draftKey(rel) : null;
  for(const id of ['cardRole', 'cardGroup', 'cardDoing', 'cardInput', 'cardOutput', 'btnAddRule', 'btnRemoveUnit']){
    document.getElementById(id).disabled = !unit;
  }
  document.getElementById('btnSaveCard').disabled = !unit || appState.savingDraftKey !== null;
  const saved = {
    role: unit?.role || '',
    group: unit?.group || '',
    doing: unit?.doing || '',
    input: unit?.input || '',
    output: unit?.output || '',
    forbidden: unit?.forbidden?.length ? unit.forbidden : (unit ? [{id:'N1', text:''}] : [])
  };
  const draft = key && readDraft(key);
  appState.cardDirty = Boolean(draft && (!sameCard(draft, saved) || appState.savingDraftKey === key));
  if(appState.cardDirty){
    showDraftNotice(memoryDrafts.has(key) ? volatileDraftNotice : '브라우저에 보관한 초안을 불러왔습니다.');
  }else{
    if(draft) clearDraft(key, draft);
    showDraftNotice('');
  }
  const card = appState.cardDirty ? draft : saved;
  document.getElementById('cardRole').value = card.role;
  document.getElementById('cardGroup').value = card.group;
  document.getElementById('cardDoing').value = card.doing;
  document.getElementById('cardInput').value = card.input;
  document.getElementById('cardOutput').value = card.output;
  document.getElementById('rulesList').replaceChildren();
  card.forbidden.forEach(r=>addRuleRow(r.id, r.text));
  refreshCardIssues(rel);
}

function addRuleRow(id, text){
  const list = document.getElementById('rulesList');
  const row = document.createElement('div');
  row.className = 'rule-row';
  row.innerHTML = `<input type="text" class="rid" value="${esc(id)}"><input type="text" class="rtxt" value="${esc(text)}" placeholder="지켜야 할 약속을 적으세요">`;
  list.appendChild(row);
}

function refreshCardIssues(rel){
  const check = appState.data?.check;
  const issues = check?.unit_issues?.[rel] || [];
  const failed = new Set(check?.failed_rules?.[rel] || []);
  const button = document.getElementById('btnUnitPrompt');
  button.disabled = !rel;
  button.textContent = issues.length ? '하네스 수정 지시서 복사' : '하네스 기능 지시서 복사';
  document.querySelectorAll('#rulesList .rule-row').forEach(row=>{
    row.classList.toggle('failed', failed.has(row.querySelector('.rid').value.trim().toUpperCase()));
  });
}

async function copyPrompt(text){
  try{
    await navigator.clipboard.writeText(text);
    toast('지시서를 클립보드에 복사했습니다.');
  }catch{
    const field = document.getElementById('copyText');
    field.value = text;
    document.getElementById('copyDialog').showModal();
    field.select();
  }
}

const blockkitRules = [
  'blocks/에는 계산과 판단만 하는 순수 함수를 둡니다.',
  '파일, 네트워크, 화면 등 외부 입출력은 doors/에서 처리합니다.',
  'app/src/main.rs와 app/src/flows/는 부품을 조립하며 판단을 두지 않습니다.',
  'CARD.md의 금지 사항마다 대응하는 시험을 작성합니다. 예를 들어 [N1]은 n1_으로 시작하는 시험에서 확인합니다.',
  '마지막에 ./check를 실행하고 실패한 항목을 수정한 뒤 다시 실행해 모든 점검을 통과시킵니다. 최종 결과와 확인하지 못한 항목이 있으면 그 사유를 보고합니다.'
].join('\n');

document.getElementById('btnUnitPrompt').onclick = ()=>{
  const rel = appState.selectedRel;
  const unit = appState.data.units.find(item=>item.rel === rel);
  if(!unit) return;
  const card = readCardEditor();
  const issues = appState.data.check?.unit_issues?.[rel] || [];
  const rules = card.forbidden.map(rule=>'[' + rule.id + '] ' + rule.text).join('\n');
  const task = issues.length ? '이 부품의 점검 실패 원인을 찾아 약속을 지키도록 수정해 주세요.' : '다음 약속 카드에 맞춰 이 부품의 기능을 구현하거나 보완해 주세요.';
  const parts = [
    task,
    '대상 부품\n' + rel + '\n역할 · ' + (card.role.trim() || (unit.kind === 'doors' ? '외부 연결' : '핵심 규칙')) + '\n그룹 · ' + (card.group.trim() || '공통'),
    '하는 일\n' + card.doing,
    '입력\n' + card.input,
    '출력\n' + card.output,
    '금지 사항\n' + (rules || '등록된 항목 없음')
  ];
  if(issues.length) parts.push('이 부품의 점검 실패 기록\n' + issues.join('\n'));
  parts.push('Blockkit 작업 규칙\n' + blockkitRules);
  copyPrompt(parts.join('\n\n'));
};

document.getElementById('portingForm').onsubmit = event=>{
  event.preventDefault();
  const sourceField = document.getElementById('portSource');
  const source = sourceField.value.trim();
  if(!source){ sourceField.focus(); toast('원본 프로젝트의 경로나 설명을 입력해 주세요.'); return; }
  const language = document.getElementById('portLanguage').value;
  const constraints = document.getElementById('portConstraints').value.trim();
  const parts = [
    '기존 프로젝트 포팅 지시서',
    'Antigravity, Claude Code 또는 Codex에서 현재 Blockkit 작업공간으로 다음 프로젝트를 포팅해 주세요.',
    '원본 언어 또는 프레임워크\n' + language,
    '원본 경로 또는 설명\n' + source,
    '핵심 기능과 제약 사항\n' + (constraints || '별도 지정 없음'),
    '작업 순서\n1. 원본 코드와 시험에서 입력, 출력, 오류 처리와 부수 효과를 확인합니다.\n2. 기존 동작을 보존할 수 있도록 기능을 블록과 통로로 나누고 각 부품의 역할과 그룹을 정합니다.\n3. 각 부품의 CARD.md에 하는 일, 입력, 출력, 금지 사항을 적고 번호별 시험을 작성합니다.\n4. 계산과 입출력을 구현한 뒤 app/src/flows/에서 연결하고 원본과 같은 시나리오로 결과를 비교합니다.',
    'Blockkit 작업 규칙\n' + blockkitRules
  ];
  copyPrompt(parts.join('\n\n'));
};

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

function markCardDirty(){
  const key = draftKey(appState.selectedRel);
  const draft = readCardEditor();
  refreshCardIssues(appState.selectedRel);
  appState.cardDirty = true;
  try{
    localStorage.setItem(key, JSON.stringify(draft));
    memoryDrafts.delete(key);
    showDraftNotice('브라우저에 초안을 임시 보관했습니다.');
  }catch{
    memoryDrafts.set(key, draft);
    showDraftNotice(volatileDraftNotice);
  }
}
for(const id of ['cardRole', 'cardGroup', 'cardDoing', 'cardInput', 'cardOutput', 'rulesList']){
  document.getElementById(id).addEventListener('input', markCardDirty);
}
window.addEventListener('beforeunload', event=>{
  if(appState.cardDirty){
    event.preventDefault();
    event.returnValue = '';
  }
});
document.getElementById('btnDiscardDraft').onclick = ()=>{
  const rel = appState.selectedRel;
  clearDraft(draftKey(rel));
  loadCardEditor(rel);
};
document.getElementById('unitSelect').onchange = e=>selectUnit(e.target.value);
document.getElementById('btnAddRule').onclick = ()=>{
  const count = document.querySelectorAll('#rulesList .rule-row').length + 1;
  addRuleRow('N' + count, '');
  markCardDirty();
};
document.getElementById('btnSaveCard').onclick = async ()=>{
  const rel = appState.selectedRel;
  const key = draftKey(rel);
  const card = readCardEditor();
  const forbidden = card.forbidden.map(rule=>({
    id: rule.id.trim() || 'N1', text: rule.text.trim()
  })).filter(rule=>rule.text);
  appState.savingDraftKey = key;
  const button = document.getElementById('btnSaveCard');
  button.disabled = true;
  try{
    const res = await api('/api/card/save', {unit_rel: rel, ...card, forbidden});
    clearDraft(key, card);
    if(draftKey(appState.selectedRel) === key && sameCard(readCardEditor(), card)){
      appState.cardDirty = false;
    }
    renderState(res.state);
    toast('약속을 저장하고 다시 점검했습니다.');
  }catch(e){ toast(e.message); }
  finally{
    appState.savingDraftKey = null;
    button.disabled = !appState.selectedRel;
  }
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

function runInputs(){
  const rawArgs = document.getElementById('runArgs').value.trim();
  return {args:rawArgs ? rawArgs.split(/\s+/) : [], stdin:document.getElementById('runStdin').value};
}

const runButton = document.getElementById('btnRunApp');
async function runApp(){
  if(runButton.disabled) return;
  runButton.disabled = true;
  const out = document.getElementById('runOut');
  out.textContent = '실행 중...';
  try{
    const res = await api('/api/run', runInputs());
    const r = res.result;
    out.textContent = `[종료 코드: ${r.exit_code}]\n` + (r.stdout || '') + (r.stderr ? `\n[오류]\n${r.stderr}` : '');
  }catch(e){ out.textContent = e.message; }
  finally{ runButton.disabled = false; }
}
runButton.onclick = runApp;

function scenarioKey(){
  return 'blockkit_scenarios:' + appState.data.project_name;
}
function readScenarios(){
  const raw = localStorage.getItem(scenarioKey());
  if(raw === null) return [];
  const list = JSON.parse(raw);
  if(!Array.isArray(list) || !list.every(item=>item && typeof item.name === 'string'
      && typeof item.stdin === 'string' && Array.isArray(item.args) && item.args.every(arg=>typeof arg === 'string'))){
    throw new Error('시나리오 저장 형식을 읽을 수 없습니다.');
  }
  return list;
}
function renderScenarios(){
  const box = document.getElementById('scenarioList');
  box.replaceChildren();
  document.getElementById('btnSaveScenario').disabled = false;
  let scenarios;
  try{ scenarios = readScenarios(); }
  catch{ box.textContent = '저장된 시나리오를 읽을 수 없습니다.'; return; }
  if(!scenarios.length){ box.textContent = '저장된 시나리오가 없습니다.'; return; }
  for(const item of scenarios){
    const row = document.createElement('div');
    row.className = 'scenario-row';
    row.innerHTML = '<span></span><button type="button" class="soft">불러와 실행</button><button type="button" class="soft">삭제</button>';
    row.querySelector('span').textContent = item.name;
    const [load, remove] = row.querySelectorAll('button');
    load.onclick = ()=>{
      if(runButton.disabled){ toast('현재 실행이 끝난 뒤 불러와 주세요.'); return; }
      document.getElementById('runArgs').value = item.args.join(' ');
      document.getElementById('runStdin').value = item.stdin;
      document.getElementById('scenarioName').value = item.name;
      runApp();
    };
    remove.onclick = ()=>{
      try{
        const remaining = readScenarios().filter(existing=>existing.name !== item.name);
        localStorage.setItem(scenarioKey(), JSON.stringify(remaining));
        renderScenarios();
        toast('시나리오를 삭제했습니다.');
      }catch{ toast('시나리오를 삭제할 수 없습니다.'); }
    };
    box.appendChild(row);
  }
}
document.getElementById('scenarioForm').onsubmit = event=>{
  event.preventDefault();
  const field = document.getElementById('scenarioName');
  const name = field.value.trim();
  if(!name){ field.focus(); toast('시나리오 이름을 입력해 주세요.'); return; }
  try{
    const list = readScenarios();
    const preset = {name, ...runInputs()};
    const index = list.findIndex(item=>item.name === name);
    if(index < 0) list.push(preset);
    else{
      if(!window.confirm('같은 이름의 시나리오를 현재 값으로 바꿀까요?')) return;
      list[index] = preset;
    }
    localStorage.setItem(scenarioKey(), JSON.stringify(list));
    renderScenarios();
    toast('시나리오를 저장했습니다.');
  }catch{ toast('시나리오를 브라우저에 저장할 수 없습니다.'); }
};
window.addEventListener('storage', event=>{
  if(appState.data && (event.key === scenarioKey() || event.key === null)) renderScenarios();
});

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

let liveWatch = true;
let watchGeneration = 0;
let watchBusy = false;
const watchButton = document.getElementById('btnWatch');
const connectionBanner = document.getElementById('connectionBanner');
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
    const reconnecting = !connectionBanner.hidden;
    connectionBanner.hidden = true;
    if(!reconnecting && watch.fingerprint === rendered?.fingerprint) return;
    const res = await api('/api/state');
    if(stillCurrent()) renderState(res.state);
  }catch(e){
    if(stillCurrent()){
      connectionBanner.hidden = false;
      watchButton.title = e.message;
    }
  }finally{ watchBusy = false; }
}

api('/api/state').then(res=>renderState(res.state)).catch(e=>{
  connectionBanner.hidden = false;
  toast(e.message);
})
  .finally(()=>setInterval(pollWatch, 3000));
</script>
</body>
</html>
"###;
