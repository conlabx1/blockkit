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

let runGeneration = 0;

function projectId(){
  return appState.data?.project_root || appState.data?.project_name || 'default';
}

const studioToken = (()=>{
  if(typeof location === 'undefined') return '';
  const fromUrl = new URLSearchParams(location.hash.slice(1)).get('token');
  try{
    if(fromUrl){ localStorage.setItem('blockkitStudioToken', fromUrl); return fromUrl; }
    return localStorage.getItem('blockkitStudioToken') || '';
  }catch(_){ return fromUrl || ''; }
})();

async function api(path, body){
  const payload = body !== undefined && path !== '/api/project/switch' && appState.data?.project_root && body.project_root === undefined
    ? {...body, project_root: appState.data.project_root}
    : body;
  const opt = payload === undefined ? {method:'GET',headers:{'X-Studio-Token':studioToken}} : {method:'POST',headers:{'Content-Type':'application/json','X-Studio-Token':studioToken},body:JSON.stringify(payload)};
  const res = await fetch(path, opt);
  const json = await res.json();
  if(res.status === 409){
    api('/api/state').then(latest=>renderState(latest.state)).catch(()=>{});
  }
  if(!res.ok || !json.ok){
    throw new Error(json.error || '요청 처리에 실패했습니다.');
  }
  return json;
}

function renderProjectSelect(projects, currentRoot, fallbackName){
  const select = document.getElementById('projectSelect');
  const list = Array.isArray(projects) && projects.length ? projects : [{name:fallbackName||'blockkit', path:currentRoot||'', active:true}];
  const counts = new Map();
  for(const item of list) counts.set(item.name, (counts.get(item.name) || 0) + 1);
  select.innerHTML = list.map(item=>{
    const parts = (item.path || '').split(/[\\/]/).filter(Boolean);
    const parent = parts.length > 1 ? parts[parts.length - 2] : '';
    const label = counts.get(item.name) > 1 && parent ? `${parent}/${item.name}` : item.name;
    return `<option value="${esc(item.path)}" title="${esc(item.path)}"${item.active?' selected':''}>${esc(label)}</option>`;
  }).join('');
  const active = list.find(item=>item.active) || list[0];
  if(active) select.value = active.path;
}

function renderState(data){
  const projectChanged = appState.data?.project_root !== data.project_root || appState.data?.project_name !== data.project_name;
  if(projectChanged){
    resetElevatorState();
    activeMapId = '';
    collapsedGroups.clear();
    archSearch.value = '';
    archStatus.value = '';
    archRole.value = '';
    appState.selectedRel = '';
    appState.cardDirty = false;
    runGeneration++;
    document.getElementById('runOut').textContent = '아직 실행하지 않았습니다.';
    selectedFrameRel = 'app/src/main.rs';
    frameLoaded = false;
    btnSaveFrame.disabled = true;
    document.getElementById('frameEditor').value = '';
  }
  appState.data = data;
  if(projectChanged) restoreNewUnitDraft();
  const previousRole = archRole.value;
  const roles = [...new Set(data.units.map(unit=>unit.role))];
  archRole.innerHTML = '<option value="">전체</option>' + roles.map(role=>`<option>${esc(role)}</option>`).join('');
  archRole.value = roles.includes(previousRole) ? previousRole : '';
  renderProjectSelect(data.projects, data.project_root, data.project_name);
  renderFrameSelect(data.architecture?.flows || []);
  if(projectChanged && document.getElementById('panelFrame').style.display === 'block'){
    loadFrameFile(selectedFrameRel);
  }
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

function towerRoof(status, name){
  let structure, label;
  if(status === 'pass'){
    label = '준공 완료';
    structure = `<div class="penthouse">${esc(name.toUpperCase())} TOWER</div>`;
  }else if(status === 'fail'){
    label = '공사 중 · 점검 필요';
    structure = `<svg class="roof-art crane" viewBox="0 0 280 94" aria-hidden="true">
      <g fill="none" stroke="#5f5843" stroke-linejoin="round">
        <path fill="#dfae55" stroke-width="2" d="M82 93V27h12v66zM28 24h202l-16 9H28z"/>
        <path stroke-width="1.4" d="m82 31 12 12-12 12 12 12-12 12 12 13M34 24l12 9 12-9 12 9 12-9 12 9 12-9 12 9 12-9 12 9 12-9 12 9 12-9 12 9 12-9"/>
        <path stroke-width="2" d="m35 24 53-17 119 17M88 7v17"/>
        <path fill="#466367" d="M76 33h18v12H76z"/><path fill="#c5e4df" d="M78 35h8v6h-8z"/>
        <path fill="#69756c" d="M27 27h15v13H27z"/><path d="M198 33v27m-1 0v3q0 6 5 2" stroke-width="2"/>
        <path fill="#778681" d="M68 87h39v6H68z"/>
      </g>
      <g class="warning-beacon" fill="#d83425"><circle cx="88" cy="6" r="6" opacity=".18"/><circle cx="88" cy="6" r="3"/></g>
    </svg>`;
  }else{
    label = '준공 직전 · 점검 대기';
    structure = `<svg class="roof-art frame" viewBox="0 0 210 66" aria-hidden="true">
      <g fill="none" stroke-linejoin="round"><path stroke="#899d9a" stroke-width="3" d="M23 64V19l17-10h149v45M40 9v45l-17 10m55-45L95 9v45m40-35 17-10v45m20 10 17-10"/>
        <path stroke="#526e72" stroke-width="4" d="M23 64V19h149v45M78 64V19m57 45V19M23 42h149"/>
        <path stroke="#708686" stroke-width="2" d="m23 63 55-44 57 44 37-44M23 19l55 44 57-44 37 44"/></g>
    </svg>`;
  }
  return `<div class="tower-roof"><svg class="tower-skyline" viewBox="0 0 680 65" preserveAspectRatio="none" aria-hidden="true">
    <path d="M0 65V42h18V27h21v24h13V34h12v-9h21v33h18V40h20v12h33V32h19v19h27v-9h25v23h219V46h20v12h12V35h24v16h19V28h8v-9h20v38h17V39h22v12h16V23h18v-9h11v9h8v30h18V38h19v27z"/></svg>
    <span class="roof-status">${label}</span><div class="roof-structure">${structure}</div></div>`;
}

function towerFloors(units){
  const lobby = {key:'lobby', level:'1F', title:'로비 · 출입구', kind:'lobby', units:[]};
  const basement = {key:'basement', level:'B1', title:'지하 기반층 · 앱 프레임', kind:'basement', units:[]};
  const groups = new Map();
  for(const unit of units){
    const group = unit.group.normalize('NFC');
    if(unit.role === '저장소') basement.units.push(unit);
    else if(unit.role === '화면·입력' || (unit.kind === 'doors' && (!group || group === '공통'))) lobby.units.push(unit);
    else{
      if(!groups.has(group)) groups.set(group, []);
      groups.get(group).push(unit);
    }
  }
  const upper = Array.from(groups.keys()).sort((a,b)=>a.localeCompare(b,'ko')).map((group,i)=>({
    key:'group:'+group, level:(i+2)+'F', title:group+' 기능층', kind:'upper', units:groups.get(group)
  }));
  return upper.reverse().concat(lobby, basement);
}

function issueBadge(lines){
  return lines.length ? `<span class="arch-issue" title="${esc(lines.join('\n'))}">문제 ${lines.length}건</span>` : '';
}

function roomCard(unit, check, activeFlow, stops){
  const problems = check.unit_issues[unit.rel] || [];
  const failures = check.failed_rules[unit.rel] || [];
  const windows = unit.forbidden.map(rule=>{
    const failed = failures.includes(rule.id.toUpperCase());
    return `<span class="rule-window${failed?' fail':''}" title="${esc(rule.text)}">${esc(rule.id)}${failed?' 실패':''}</span>`;
  }).join('');
  const firstLine = unit.doing.trim().split(/[\r\n]/,1)[0];
  const summary = firstLine.replace(/([.!?。！？])\s+.*$/, '$1') || unit.name;
  const selected = activeMapId === unit.rel;
  const state = selected ? 'selected' : stops.has(unit.rel) ? 'neighbor' : activeFlow ? 'dimmed' : '';
  return `<button type="button" data-node="${esc(unit.rel)}" aria-pressed="${selected}" class="arch-node room ${state}${problems.length?' has-issue':''}">
    <strong class="room-title">${esc(summary)}</strong>
    <span class="room-meta"><span class="unit-rel">${esc(unit.rel)}</span><span class="role-badge">${esc(unit.role)}</span></span>
    ${windows ? `<span class="room-windows">${windows}</span>` : ''}${issueBadge(problems)}</button>`;
}

function frameCards(architecture, check, appIssues, problemsOnly, archRoleValue, matches){
  if(archRoleValue) return [];
  const cards = [];
  if((!problemsOnly || appIssues.length > 0) && matches('app 조립 프레임 main.rs 지하 기반층 b1')){
    const badge = appIssues.length ? issueBadge(appIssues) : '<span class="frame-badge">조립 정상</span>';
    const appSelected = elevatorState.selectedFrame === 'app';
    cards.push(`<button type="button" data-frame="app" class="arch-node room frame-card${appSelected?' selected':''}${appIssues.length?' has-issue':''}" aria-pressed="${appSelected}">
      <strong class="room-title">app 조립 프레임</strong>
      <span class="room-meta"><span class="unit-rel">app/src/main.rs</span><span class="role-badge">흐름 ${architecture.flows.length}개</span></span>
      ${badge}</button>`);
  }
  const gates = check.gates || [];
  const okCount = gates.filter(g=>g.status === 'ok').length;
  const failCount = gates.filter(g=>g.status === 'fail').length;
  const skipCount = gates.filter(g=>g.status !== 'ok' && g.status !== 'fail').length;
  if((!problemsOnly || failCount > 0) && matches('안전 틀 점검 관문 tools/check 지하 기반층 b1')){
    const statusBadge = failCount
      ? `<span class="arch-issue">실패 ${failCount}건</span>`
      : skipCount
        ? `<span class="frame-badge warn">대기 ${skipCount}건</span>`
        : '<span class="frame-badge">전체 통과</span>';
    const checkSelected = elevatorState.selectedFrame === 'check';
    cards.push(`<button type="button" data-frame="check" class="arch-node room frame-card${checkSelected?' selected':''}${failCount?' has-issue':''}" aria-pressed="${checkSelected}">
      <strong class="room-title">안전 틀 · 점검 관문</strong>
      <span class="room-meta"><span class="unit-rel">tools/check</span><span class="role-badge">관문 ${okCount}/${gates.length}</span></span>
      ${statusBadge}</button>`);
  }
  return cards;
}

function renderArchitecture(){
  if(!appState.data) return;
  const {units, architecture, check, project_name} = appState.data;
  const query = archSearch.value.trim().normalize('NFC').toLowerCase();
  const matches = text=>text.normalize('NFC').toLowerCase().includes(query);
  const issues = check.unit_issues;
  const appIssues = issues.app || [];
  const flowIssues = new Map(architecture.flows.map(flow=>[flow.id, appIssues.filter(line=>{
    const pos = line.indexOf(flow.id);
    return pos >= 0 && !/[\w./-]/.test(line.charAt(pos + flow.id.length));
  })]));
  const problemsOnly = archStatus.value === 'issues';
  const allFloors = towerFloors(units);
  const matchesFloor = floor=>matches(floor.title) || matches(floor.level) || (floor.kind === 'upper' && (matches('기능별 층') || matches('기능층')));
  const matchingFloorUnits = new Set(allFloors.filter(matchesFloor)
    .flatMap(floor=>floor.units.map(unit=>unit.rel)));
  const matchingFlows = architecture.flows.filter(flow=>matches(flow.id));
  const matchingFlowUnits = new Set(matchingFlows.flatMap(flow=>flow.uses));
  const roleUnits = units.filter(unit=>!archRole.value || archRole.value === unit.role);
  const roleIds = new Set(roleUnits.map(unit=>unit.rel));
  const unitMatches = new Set(roleUnits.filter(unit=>
    matchingFloorUnits.has(unit.rel) || [unit.rel,unit.role,unit.group,unit.doing].some(matches)
  ).map(unit=>unit.rel));
  const visibleIds = new Set(roleUnits.filter(unit=>
    (!problemsOnly || issues[unit.rel]?.length) && (unitMatches.has(unit.rel) || matchingFlowUnits.has(unit.rel))
  ).map(unit=>unit.rel));
  const visibleFlows = architecture.flows.filter(flow=>{
    const nameMatches = matches(flow.id);
    const ownStatusMatches = !problemsOnly || flowIssues.get(flow.id).length > 0;
    if(!archRole.value && nameMatches && ownStatusMatches) return true;
    return flow.uses.some(rel=>roleIds.has(rel) && (nameMatches || unitMatches.has(rel)) &&
      (ownStatusMatches || issues[rel]?.length));
  });
  const activeFlow = visibleFlows.find(flow=>flow.id === activeMapId);
  const stops = new Set(activeFlow?.uses || []);
  const flowNodes = visibleFlows.map(flow=>{
    const selected = flow.id === activeMapId;
    const state = selected ? 'selected' : flow.uses.includes(activeMapId) ? 'neighbor' : '';
    const problems = flowIssues.get(flow.id);
    return `<button type="button" class="arch-node flow ${state}${problems.length?' has-issue':''}" data-node="${esc(flow.id)}"
      aria-pressed="${selected}" title="${esc(flow.id)}"><span class="flow-name">${esc(flow.id.replace(/^app\/src\//,''))}</span>
      <span class="flow-count">연결 부품 ${flow.uses.length}개</span>${flow.unlinked === true ? '<span class="flow-unlinked">미연결</span>' : ''}${issueBadge(problems)}</button>`;
  }).join('');

  const filtered = query || archRole.value || problemsOnly;
  document.getElementById('filterNotice').hidden = !(filtered && appState.selectedRel && !visibleIds.has(appState.selectedRel));
  const floors = allFloors.map(floor=>{
    const rooms = floor.units.filter(unit=>visibleIds.has(unit.rel));
    const basement = floor.kind === 'basement';
    const frames = basement ? frameCards(architecture, check, appIssues, problemsOnly, archRole.value, matches) : [];
    const floorOnlyMatch = !archRole.value && !problemsOnly && matchesFloor(floor);
    const totalCount = frames.length + rooms.length;
    if(!totalCount && filtered && !floorOnlyMatch) return '';
    const stopped = rooms.some(unit=>unit.rel === activeMapId || stops.has(unit.rel));
    const collapsed = collapsedGroups.has(floor.key);
    const contentHtml = frames.concat(rooms.map(unit=>roomCard(unit,check,activeFlow,stops))).join('');
    const countLabel = basement ? `기반 ${frames.length} · 부품 ${rooms.length}` : `${totalCount}개`;
    return `<section class="tower-floor ${floor.kind}${stopped?' stopped':''}"><h3 class="floor-heading">
      <button type="button" class="group-toggle" data-group="${esc(floor.key)}" aria-expanded="${!collapsed}">
        <span class="floor-level">${esc(floor.level)}</span><span class="floor-title">${esc(floor.title)}</span>
        ${stopped?'<span class="stop-badge">정차</span>':''}<span class="group-count">${countLabel}</span></button></h3>
      <div class="floor-rooms"${collapsed?' hidden':''}>${contentHtml || '<p class="arch-empty">표시할 부품이 없습니다.</p>'}</div>
      </section>`;
  }).join('');

  const focused = archContent.contains(document.activeElement) ? document.activeElement.dataset : null;
  const status = check.status === 'pass' || check.status === 'fail' ? check.status : 'skip';
  const routeCount = activeFlow ? 1 : visibleFlows.filter(flow=>flow.uses.includes(activeMapId)).length;
  archContent.style.setProperty('--route-width', (routeCount+1)*6+'px');
  if(elevatorState.moving){
    const oldTrack = archContent.querySelector('.elevator-track');
    const oldCar = document.getElementById('elevatorCar');
    const currentY = oldTrack && oldCar ? oldCar.getBoundingClientRect().top - oldTrack.getBoundingClientRect().top - (oldTrack.clientTop || 0) : NaN;
    if(Number.isFinite(currentY)) elevatorState.y = currentY;
  }
  archContent.innerHTML = `<div class="tower-site ${status}">${towerRoof(status,project_name)}
    <div class="tower-body">${status === 'fail'?'<div class="scaffolding" aria-hidden="true"></div>':''}
      <section class="elevator-shaft"><div class="elevator-track" aria-hidden="true"><div class="elevator-cable" id="elevatorCable"></div><div class="elevator-car" id="elevatorCar"><div id="elevatorLed">● 1F</div><div class="elevator-car-door"></div></div></div>
        <div class="shaft-controls"><h3 class="shaft-title"><svg viewBox="0 0 20 16" aria-hidden="true"><path d="M5 14V2L1 6m4-4 4 4m6-4v12l-4-4m4 4 4-4"/></svg>엘리베이터 샤프트</h3><div class="flow-list">${flowNodes || '<p class="arch-empty">표시할 흐름이 없습니다.</p>'}</div></div></section>
      <div class="tower-floors">${floors || '<p class="arch-empty">표시할 부품이 없습니다.</p>'}</div></div></div>`;
  if(focused){
    Array.from(archContent.querySelectorAll('button')).find(button=>
      focused.node ? button.dataset.node === focused.node : button.dataset.group === focused.group
    )?.focus({preventScroll:true});
  }
  drawArchitectureEdges(true);
}

function drawArchitectureEdges(animate = false){
  if(!appState.data) return;
  const origin = archEdges.getBoundingClientRect();
  const nodes = new Map();
  for(const node of archContent.querySelectorAll('.flow, .floor-rooms:not([hidden]) .room')){
    nodes.set(node.dataset.node, node.getBoundingClientRect());
  }
  const edges = appState.data.architecture.edges.filter(({from,to})=>
    (from === activeMapId || to === activeMapId) && nodes.has(from) && nodes.has(to)
  );
  const sources = [...new Set(edges.map(edge=>edge.from))];
  const shaftRight = archContent.querySelector('.elevator-shaft').getBoundingClientRect().right - origin.left;
  const floorLeft = archContent.querySelector('.tower-floors').getBoundingClientRect().left - origin.left;
  archEdges.innerHTML = edges.map(({from,to})=>{
    const flow = nodes.get(from), room = nodes.get(to);
    const lane = (sources.indexOf(from)+1)/(sources.length+1);
    const x1 = flow.right - origin.left, y1 = flow.top + flow.height/2 - origin.top;
    const rail = shaftRight + (floorLeft-shaftRight)*lane;
    const x2 = room.left + room.width*(.25+.5*lane) - origin.left, y2 = room.top - origin.top;
    const d = `M ${x1} ${y1} H ${rail} V ${y2-3-5*lane} H ${x2} V ${y2}`;
    return `<path class="arch-edge" data-from="${esc(from)}" data-to="${esc(to)}" d="${d}"/><circle class="route-end" cx="${x2}" cy="${y2}" r="3"/>`;
  }).join('');
  updateElevator(animate);
}

const elevatorState = { y: null, targetY: null, level: '1F', moving: false, raf1: 0, raf2: 0, timer: null, selectedFrame: '', flowStopIndex: 0 };
function resetElevatorState(){
  cancelAnimationFrame(elevatorState.raf1);
  cancelAnimationFrame(elevatorState.raf2);
  clearTimeout(elevatorState.timer);
  Object.assign(elevatorState, { y: null, targetY: null, level: '1F', moving: false, raf1: 0, raf2: 0, timer: null, selectedFrame: '', flowStopIndex: 0 });
}
function resolveElevatorTarget(){
  const room = archContent.querySelector('.floor-rooms:not([hidden]) .room.selected:not(.frame-card)');
  if(room) return room;
  const hiddenHeading = archContent.querySelector('.floor-rooms[hidden] .room.selected')?.closest('.tower-floor')?.querySelector('.floor-heading');
  if(hiddenHeading) return hiddenHeading;
  if(elevatorState.selectedFrame){
    const frame = archContent.querySelector(`.floor-rooms:not([hidden]) [data-frame="${elevatorState.selectedFrame}"]`) || archContent.querySelector('.tower-floor.basement .floor-heading');
    if(frame) return frame;
  }
  const stoppedFloors = Array.from(archContent.querySelectorAll('.tower-floor.stopped'));
  if(stoppedFloors.length){
    const floor = stoppedFloors[elevatorState.flowStopIndex % stoppedFloors.length];
    return floor.querySelector('.floor-rooms:not([hidden]) .room.neighbor') || floor.querySelector('.floor-heading') || floor;
  }
  return archContent.querySelector('.tower-floor.lobby .floor-heading') || archContent.querySelector('.tower-floor.lobby')
    || archContent.querySelector('.tower-floor .floor-heading') || archContent.querySelector('.tower-floor');
}
function updateElevator(animate = true){
  const track = archContent.querySelector('.elevator-track');
  const car = document.getElementById('elevatorCar');
  const cable = document.getElementById('elevatorCable');
  const led = document.getElementById('elevatorLed');
  const target = resolveElevatorTarget();
  if(!track || !car || !cable || !led || !target) return;
  const trackRect = track.getBoundingClientRect();
  const targetRect = target.getBoundingClientRect();
  if(trackRect.height <= 0 || targetRect.height <= 0) return;
  const maxTravel = Math.max(0, trackRect.height - car.offsetHeight);
  const rawY = targetRect.top + targetRect.height / 2 - trackRect.top - car.offsetHeight / 2;
  const targetY = Math.round(Math.max(0, Math.min(maxTravel, rawY)));
  const level = target.closest('.tower-floor')?.querySelector('.floor-level')?.textContent || '1F';
  const reducedMotion = typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  if(!animate && elevatorState.moving){
    if(Math.abs(targetY - (elevatorState.targetY ?? targetY)) <= 2) return;
    elevatorState.targetY = targetY;
    elevatorState.level = level;
    const dir = targetY < (elevatorState.y ?? targetY) ? '▲' : targetY > (elevatorState.y ?? targetY) ? '▼' : '●';
    led.textContent = `${dir} ${level}`;
    if(elevatorState.raf1 === 0 && elevatorState.raf2 === 0){
      car.style.transform = `translateY(${targetY}px)`;
      cable.style.height = `${targetY}px`;
      elevatorState.y = targetY;
    }
    return;
  }
  cancelAnimationFrame(elevatorState.raf1);
  cancelAnimationFrame(elevatorState.raf2);
  clearTimeout(elevatorState.timer);
  elevatorState.raf1 = 0;
  elevatorState.raf2 = 0;
  elevatorState.timer = null;
  const fromY = elevatorState.y === null ? targetY : Math.round(Math.max(0, Math.min(maxTravel, elevatorState.y)));
  if(!animate || reducedMotion || Math.abs(targetY - fromY) <= 2){
    car.style.transition = 'none';
    cable.style.transition = 'none';
    car.style.transform = `translateY(${targetY}px)`;
    cable.style.height = `${targetY}px`;
    car.classList.remove('moving');
    car.classList.add('arrived');
    led.textContent = `● ${level}`;
    elevatorState.y = targetY;
    elevatorState.targetY = targetY;
    elevatorState.level = level;
    elevatorState.moving = false;
    return;
  }
  const dir = targetY < fromY ? '▲' : '▼';
  car.style.transition = 'none';
  cable.style.transition = 'none';
  car.style.transform = `translateY(${fromY}px)`;
  cable.style.height = `${fromY}px`;
  car.classList.remove('arrived');
  car.classList.add('moving');
  led.textContent = `${dir} ${level}`;
  elevatorState.targetY = targetY;
  elevatorState.level = level;
  elevatorState.moving = true;
  void car.offsetHeight;
  elevatorState.raf1 = requestAnimationFrame(()=>{
    elevatorState.raf1 = 0;
    elevatorState.raf2 = requestAnimationFrame(()=>{
      elevatorState.raf2 = 0;
      car.style.transition = '';
      cable.style.transition = '';
      const finalY = elevatorState.targetY ?? targetY;
      car.style.transform = `translateY(${finalY}px)`;
      cable.style.height = `${finalY}px`;
      elevatorState.y = finalY;
    });
  });
  elevatorState.timer = setTimeout(()=>{
    elevatorState.timer = null;
    const finalY = elevatorState.targetY ?? targetY;
    const finalLevel = elevatorState.level || level;
    elevatorState.y = finalY;
    elevatorState.moving = false;
    car.classList.remove('moving');
    car.classList.add('arrived');
    led.textContent = `● ${finalLevel}`;
  }, 480);
}
if(typeof ResizeObserver === 'function') new ResizeObserver(() => drawArchitectureEdges(false)).observe(archContent);
else window.addEventListener('resize', () => drawArchitectureEdges(false));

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
  if(button.dataset.frame === 'app'){
    elevatorState.selectedFrame = 'app';
    elevatorState.flowStopIndex = 0;
    activeMapId = '';
    collapsedGroups.delete('basement');
    renderArchitecture();
    switchTab('frame');
    return;
  }
  if(button.dataset.frame === 'check'){
    elevatorState.selectedFrame = 'check';
    elevatorState.flowStopIndex = 0;
    activeMapId = '';
    collapsedGroups.delete('basement');
    renderArchitecture();
    const raw = document.querySelector('details.raw-log');
    if(raw){ raw.open = true; raw.scrollIntoView({behavior:'smooth', block:'nearest'}); }
    return;
  }
  const id = button.dataset.node;
  const flow = appState.data.architecture.flows.find(flow=>flow.id === id);
  if(flow){
    elevatorState.selectedFrame = '';
    elevatorState.flowStopIndex = activeMapId === flow.id ? elevatorState.flowStopIndex + 1 : 0;
    const stops = new Set(flow.uses);
    for(const floor of towerFloors(appState.data.units)){
      if(floor.units.some(unit=>stops.has(unit.rel))) collapsedGroups.delete(floor.key);
    }
    selectFlow(flow);
  }else selectUnit(id);
  switchTab('card');
});
archSearch.oninput = renderArchitecture;
archStatus.onchange = archRole.onchange = renderArchitecture;
document.getElementById('archCollapse').onclick = ()=>{
  for(const floor of towerFloors(appState.data?.units || [])) collapsedGroups.add(floor.key);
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
  return 'blockkit_new_unit:' + projectId();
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
  if(nodeId === rel){
    elevatorState.selectedFrame = '';
    elevatorState.flowStopIndex = 0;
  }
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
  return `blockkit_draft:${projectId()}:${rel}`;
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

async function copyPrompt(text, message = '지시서를 클립보드에 복사했습니다.'){
  try{
    await navigator.clipboard.writeText(text);
    toast(message);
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
    'Antigravity, Claude Code, Codex 또는 Hermes에서 현재 Blockkit 작업공간으로 다음 프로젝트를 포팅해 주세요.',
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
  let largest = 0n;
  for(const field of document.querySelectorAll('#rulesList .rid')){
    const match = /^N(\d+)$/i.exec(field.value.trim());
    if(match){
      const number = BigInt(match[1]);
      if(number > largest) largest = number;
    }
  }
  addRuleRow('N' + (largest + 1n), '');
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
  try{ const res = await api('/api/check', {offline:false}); renderState(res.state); toast('점검이 끝났습니다.'); }
  catch(e){ toast(e.message); }
};

document.getElementById('btnUndo').onclick = async ()=>{
  try{ const res = await api('/api/undo', {}); renderState(res.state); toast('직전 상태로 되돌렸습니다.'); }
  catch(e){ toast(e.message); }
};

function isStringArray(value){
  return Array.isArray(value) && value.every(item=>typeof item === 'string');
}

function parseRunArgs(raw){
  if(raw.trimStart().startsWith('[')){
    try{
      const array = JSON.parse(raw);
      if(isStringArray(array)) return array;
    }catch{}
  }
  const args = [];
  let value = '', quote = '', started = false;
  for(let i=0; i<raw.length; i++){
    const char = raw[i], next = raw[i+1];
    const escapable = quote === '"' ? /["\\]/ : /[\s"'\\]/;
    if(!quote && /\s/.test(char)){
      if(started) args.push(value);
      value = ''; started = false;
      continue;
    }
    started = true;
    if(char === quote){
      quote = '';
    }else if(!quote && (char === '"' || char === "'")){
      quote = char;
    }else if(char === '\\' && quote !== "'" && next !== undefined && escapable.test(next)){
      value += next;
      i++;
    }else{
      value += char;
    }
  }
  if(quote) throw new Error('실행할 값의 따옴표를 닫아 주세요.');
  if(started) args.push(value);
  return args;
}

function formatRunArgs(args){
  if(args.some(arg=>/[\r\n]/.test(arg))) return JSON.stringify(args);
  return args.map(arg=>{
    if(arg && !arg.startsWith('[') && !/[\s"'\\]/.test(arg)) return arg;
    return '"' + arg.replace(/["\\]/g, '\\$&') + '"';
  }).join(' ');
}

function runInputs(){
  return {args:parseRunArgs(document.getElementById('runArgs').value), stdin:document.getElementById('runStdin').value};
}

const runButton = document.getElementById('btnRunApp');
async function runApp(){
  if(runButton.disabled) return;
  runButton.disabled = true;
  const gen = runGeneration;
  const out = document.getElementById('runOut');
  out.textContent = '실행 중...';
  try{
    const res = await api('/api/run', runInputs());
    if(gen !== runGeneration) return;
    const r = res.result;
    out.textContent = `[종료 코드: ${r.exit_code}]\n` + (r.stdout || '') + (r.stderr ? `\n[오류]\n${r.stderr}` : '');
  }catch(e){
    if(gen === runGeneration) out.textContent = e.message;
  }
  finally{ runButton.disabled = false; }
}
runButton.onclick = runApp;

function scenarioKey(){
  return 'blockkit_scenarios:' + projectId();
}
function readScenarios(){
  const raw = localStorage.getItem(scenarioKey());
  if(raw === null) return [];
  const list = JSON.parse(raw);
  if(!Array.isArray(list)) throw new Error('시나리오 저장 형식을 읽을 수 없습니다.');
  return list.filter(item=>item && typeof item.name === 'string' && item.name.trim() &&
    typeof item.stdin === 'string' && isStringArray(item.args));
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
      document.getElementById('runArgs').value = formatRunArgs(item.args);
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
  let inputs;
  try{ inputs = runInputs(); }
  catch(e){ toast(e.message); return; }
  try{
    const list = readScenarios();
    const preset = {name, ...inputs};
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

let selectedFrameRel = 'app/src/main.rs';
let frameLoaded = false;
const frameSelect = document.getElementById('frameSelect');
const frameEditor = document.getElementById('frameEditor');
const btnSaveFrame = document.getElementById('btnSaveFrame');

function renderFrameSelect(flows){
  const files = ['app/src/main.rs', ...flows.map(f=>f.id).filter(id=>id !== 'app/src/main.rs')];
  frameSelect.innerHTML = files.map(rel=>`<option value="${esc(rel)}">${esc(rel)}</option>`).join('');
  if(!files.includes(selectedFrameRel)){
    selectedFrameRel = 'app/src/main.rs';
    frameLoaded = false;
    btnSaveFrame.disabled = true;
    frameEditor.value = '';
    if(document.getElementById('panelFrame').style.display === 'block') loadFrameFile(selectedFrameRel);
  }
  frameSelect.value = selectedFrameRel;
}

async function loadFrameFile(rel){
  if(!rel) return;
  const reqRoot = appState.data?.project_root || '';
  selectedFrameRel = rel;
  frameSelect.value = rel;
  frameLoaded = false;
  btnSaveFrame.disabled = true;
  try{
    const res = await api('/api/frame/read', {rel});
    if(selectedFrameRel === rel && (appState.data?.project_root || '') === reqRoot){
      frameEditor.value = res.content;
      frameLoaded = true;
      btnSaveFrame.disabled = false;
    }
  }catch(e){ toast(e.message); }
}

frameSelect.onchange = ()=> loadFrameFile(frameSelect.value);

document.getElementById('newFlowForm').onsubmit = async e=>{
  e.preventDefault();
  const input = document.getElementById('newFlowName');
  const name = input.value.trim();
  if(!name) return;
  const rel = `app/src/flows/${name}.rs`;
  try{
    const res = await api('/api/frame/save', {rel, content:'pub fn run() {}\n', create_only:true});
    selectedFrameRel = rel;
    input.value = '';
    renderState(res.state);
    await loadFrameFile(rel);
    toast(rel + ' 흐름을 추가했습니다.');
  }catch(err){ toast(err.message); }
};

btnSaveFrame.onclick = async ()=>{
  if(!frameLoaded) return;
  const rel = frameSelect.value || 'app/src/main.rs';
  try{
    const res = await api('/api/frame/save', {rel, content:frameEditor.value});
    renderState(res.state);
    toast('앱 프레임을 저장하고 점검했습니다.');
  }catch(err){ toast(err.message); }
};

document.getElementById('btnCopyFramePrompt').onclick = async ()=>{
  const rel = frameSelect.value || 'app/src/main.rs';
  const goal = document.getElementById('frameGoal').value.trim() || '앱 조립 구조를 개선해 주세요.';
  const prompt = [
    '이 작업은 blockkit 기반 프로젝트의 지하 기반층(앱 조립 프레임) 수정입니다.',
    `대상 파일: ${rel}`,
    '규칙: 조립 파일(app/src/main.rs, app/src/flows/*.rs)에는 if/match 판단이나 직접 파일·네트워크 접근을 넣지 말고, 블록과 통로를 이어 주는 코드만 작성합니다.',
    `요청 사항: ${goal}`,
    '마지막에 ./check를 실행해 모든 점검을 통과시킵니다.'
  ].join('\n\n');
  await copyPrompt(prompt, '프레임 수정 지시서를 복사했습니다.');
};

function switchTab(name){
  document.querySelectorAll('.tab').forEach(x=>x.classList.toggle('active', x.dataset.tab===name));
  document.getElementById('panelCard').style.display = name==='card'?'block':'none';
  document.getElementById('panelFrame').style.display = name==='frame'?'block':'none';
  document.getElementById('panelRun').style.display = name==='run'?'block':'none';
  document.getElementById('panelHistory').style.display = name==='history'?'block':'none';
  document.getElementById('panelHarness').style.display = name==='harness'?'block':'none';
  if(name==='frame' && !frameLoaded) loadFrameFile(selectedFrameRel || 'app/src/main.rs');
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

async function switchProject(path){
  toast('프로젝트를 전환하는 중...');
  const res = await api('/api/project/switch', {path});
  renderState(res.state);
  toast(res.state.project_name + ' 프로젝트를 열었습니다.');
}

document.getElementById('projectSelect').onchange = async e=>{
  const prev = appState.data?.project_root || '';
  try{ await switchProject(e.target.value); }
  catch(err){
    e.target.value = prev;
    toast(err.message);
  }
};

const projectDialog = document.getElementById('projectDialog');
const projectPathInput = document.getElementById('projectPathInput');
document.getElementById('btnAddProject').onclick = ()=>{
  projectPathInput.value = '';
  projectDialog.showModal();
  projectPathInput.focus();
};
document.getElementById('btnCloseProjectDialog').onclick = ()=>projectDialog.close();
document.getElementById('projectDialogForm').onsubmit = async e=>{
  e.preventDefault();
  try{
    await switchProject(projectPathInput.value);
    projectDialog.close();
  }catch(err){ toast(err.message); }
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
    if(!reconnecting && watch.fingerprint === rendered?.fingerprint && watch.project_root === rendered?.project_root) return;
    const res = await api('/api/state');
    if(stillCurrent()) renderState(res.state);
  }catch(e){
    if(stillCurrent()){
      connectionBanner.hidden = false;
      watchButton.title = e.message;
    }
  }finally{ watchBusy = false; }
}

if(typeof window === 'undefined' || !window.__BLOCKKIT_STUDIO_TEST__){
  api('/api/state').then(res=>renderState(res.state)).catch(e=>{
    connectionBanner.hidden = false;
    toast(e.message);
  })
    .finally(()=>setInterval(pollWatch, 3000));
}

if(typeof module !== 'undefined' && module.exports){
  module.exports = { esc, sameCard, towerFloors, elevatorState, resetElevatorState, resolveElevatorTarget, updateElevator, drawArchitectureEdges, renderArchitecture, selectFlow, renderState, appState };
}
