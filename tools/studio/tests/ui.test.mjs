import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

function el(extra = {}) {
  return {
    classList: { set: new Set(), add(c) { this.set.add(c); }, remove(c) { this.set.delete(c); }, toggle() {} },
    style: { setProperty() {} },
    dataset: {},
    value: '',
    textContent: '',
    innerHTML: '',
    hidden: false,
    disabled: false,
    offsetHeight: 0,
    addEventListener() {},
    querySelector() { return null; },
    querySelectorAll() { return []; },
    contains() { return false; },
    closest() { return null; },
    getBoundingClientRect() { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0 }; },
    ...extra,
  };
}

const selectors = {};
const elements = {
  archContent: el({ querySelector: sel => selectors[sel] ?? null }),
};
let rafId = 0;
globalThis.window = { __BLOCKKIT_STUDIO_TEST__: true, addEventListener() {}, matchMedia: () => ({ matches: false }) };
globalThis.document = {
  activeElement: null,
  getElementById: id => (elements[id] ??= el()),
  querySelector: () => null,
  querySelectorAll: () => [],
  createElement: () => el(),
};
globalThis.requestAnimationFrame = () => ++rafId;
globalThis.cancelAnimationFrame = () => {};

const ui = createRequire(import.meta.url)('../src/ui.js');

function clearSelectors() {
  for (const key of Object.keys(selectors)) delete selectors[key];
}

test('esc는 HTML 특수 문자를 모두 바꾼다', () => {
  assert.equal(ui.esc(`<a href="x">'&'</a>`), '&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;');
  assert.equal(ui.esc(null), '');
});

test('sameCard는 같은 카드와 바뀐 카드를 구분한다', () => {
  const base = { role: '핵심 규칙', group: '정산', doing: '계산', input: '숫자', output: '합계', forbidden: [{ id: 'N1', text: '음수 금지' }] };
  const copy = structuredClone(base);
  assert.equal(ui.sameCard(base, copy), true);
  assert.equal(ui.sameCard(base, { ...copy, forbidden: [{ id: 'N1', text: '0 금지' }] }), false);
  assert.equal(ui.sameCard(base, { ...copy, forbidden: [{ id: 'N2', text: '음수 금지' }] }), false);
  assert.equal(ui.sameCard(base, { ...copy, forbidden: [...copy.forbidden, { id: 'N2', text: '빈 값 금지' }] }), false);
  assert.equal(ui.sameCard(base, { ...copy, role: '저장소' }), false);
  assert.equal(ui.sameCard(base, { ...copy, doing: '저장' }), false);
  assert.ok(!ui.sameCard(null, base));
});

test('towerFloors는 그룹별 층을 정렬하고 로비와 B1 기반층을 나눈다', () => {
  const floors = ui.towerFloors([
    { rel: 'blocks/a', role: '핵심 규칙', group: '정산', kind: 'blocks' },
    { rel: 'blocks/b', role: '핵심 규칙', group: '인증', kind: 'blocks' },
    { rel: 'doors/io', role: '외부 연결', group: '공통', kind: 'doors' },
    { rel: 'doors/db', role: '저장소', group: '', kind: 'doors' },
    { rel: 'blocks/ui', role: '화면·입력', group: '정산', kind: 'blocks' },
  ]);
  assert.deepEqual(floors.map(f => f.level), ['3F', '2F', '1F', 'B1']);
  assert.deepEqual(floors.map(f => f.key), ['group:정산', 'group:인증', 'lobby', 'basement']);
  assert.deepEqual(floors.map(f => f.units.map(u => u.rel)), [['blocks/a'], ['blocks/b'], ['doors/io', 'blocks/ui'], ['doors/db']]);
});

test('resolveElevatorTarget은 숨은 층의 방 대신 그 층 제목을 고른다', () => {
  clearSelectors();
  ui.resetElevatorState();
  const heading = el();
  const floor = el({ querySelector: sel => (sel === '.floor-heading' ? heading : null) });
  const lobbyHeading = el();
  selectors['.floor-rooms[hidden] .room.selected'] = el({ closest: sel => (sel === '.tower-floor' ? floor : null) });
  selectors['.tower-floor.lobby .floor-heading'] = lobbyHeading;
  assert.equal(ui.resolveElevatorTarget(), heading);
  const visibleRoom = el();
  selectors['.floor-rooms:not([hidden]) .room.selected:not(.frame-card)'] = visibleRoom;
  assert.equal(ui.resolveElevatorTarget(), visibleRoom);
  clearSelectors();
  selectors['.tower-floor.lobby .floor-heading'] = lobbyHeading;
  assert.equal(ui.resolveElevatorTarget(), lobbyHeading);
});

test('resetElevatorState는 엘리베이터 상태를 처음으로 되돌린다', () => {
  Object.assign(ui.elevatorState, { y: 120, targetY: 200, level: '3F', moving: true, raf1: 7, raf2: 8, timer: null, selectedFrame: 'app', flowStopIndex: 2 });
  ui.resetElevatorState();
  assert.deepEqual({ ...ui.elevatorState }, { y: null, targetY: null, level: '1F', moving: false, raf1: 0, raf2: 0, timer: null, selectedFrame: '', flowStopIndex: 0 });
});

test('움직이는 중 2px 이내의 크기 변화는 이동을 끊지 않는다', () => {
  clearSelectors();
  ui.resetElevatorState();
  selectors['.elevator-track'] = el({ getBoundingClientRect: () => ({ top: 0, left: 0, right: 50, bottom: 400, width: 50, height: 400 }) });
  const car = document.getElementById('elevatorCar');
  car.offsetHeight = 40;
  let top = 180;
  const level = el({ textContent: '2F' });
  const floor = el({ querySelector: sel => (sel === '.floor-level' ? level : null) });
  selectors['.floor-rooms:not([hidden]) .room.selected:not(.frame-card)'] = el({
    closest: sel => (sel === '.tower-floor' ? floor : null),
    getBoundingClientRect: () => ({ top, left: 60, right: 200, bottom: top + 40, width: 140, height: 40 }),
  });
  ui.elevatorState.y = 0;

  ui.updateElevator(true);
  const raf1 = ui.elevatorState.raf1;
  assert.equal(ui.elevatorState.moving, true);
  assert.equal(ui.elevatorState.targetY, 180);
  assert.notEqual(raf1, 0);
  assert.equal(car.style.transform, 'translateY(0px)');
  assert.equal(document.getElementById('elevatorLed').textContent, '▼ 2F');

  top = 181;
  ui.updateElevator(false);
  assert.equal(ui.elevatorState.moving, true);
  assert.equal(ui.elevatorState.targetY, 180);
  assert.equal(ui.elevatorState.raf1, raf1);

  top = 230;
  ui.updateElevator(false);
  assert.equal(ui.elevatorState.moving, true);
  assert.equal(ui.elevatorState.targetY, 230);
  assert.equal(ui.elevatorState.raf1, raf1);
  assert.equal(car.style.transform, 'translateY(0px)');

  ui.resetElevatorState();
});
