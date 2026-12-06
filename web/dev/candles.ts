/**
 * Development page for the candle chart. Open
 * http://localhost:5180/dev/candles.html with the dev server running.
 * Query: ?theme=<preset id> starts on that preset, ?reduced=1 forces reduced motion.
 */
import { CANDLE_PRESETS, createCandleChart, type CandleChartHandle } from '../src/landing/candles';

const root = document.querySelector<HTMLElement>('[data-candles]');
const list = document.querySelector<HTMLElement>('[data-presets]');
if (!root || !list) throw new Error('candles dev page: markup missing');

const params = new URLSearchParams(location.search);
const startId = params.get('theme') ?? 'graphite';
const start = CANDLE_PRESETS.find((preset) => preset.id === startId) ?? CANDLE_PRESETS[0];

let handle: CandleChartHandle | undefined = createCandleChart(root, {
  theme: start?.theme,
  reducedMotion: params.has('reduced') ? true : undefined,
});

const buttons: HTMLButtonElement[] = [];
for (const preset of CANDLE_PRESETS) {
  const item = document.createElement('li');
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'preset';
  button.setAttribute('aria-label', preset.name);
  button.title = preset.name;
  button.setAttribute('aria-pressed', String(preset === start));
  const chip = document.createElement('span');
  chip.className = 'preset__chip';
  chip.style.setProperty('--chip-up', preset.theme.up);
  chip.style.setProperty('--chip-down', preset.theme.down);
  button.append(chip);
  button.addEventListener('click', () => {
    handle?.setTheme(preset.theme);
    for (const other of buttons) other.setAttribute('aria-pressed', String(other === button));
  });
  buttons.push(button);
  item.append(button);
  list.append(item);
}

// For the capture scripts.
Object.assign(window, {
  candles: {
    get state() {
      return handle?.state;
    },
    destroy() {
      handle?.destroy();
      handle = undefined;
    },
  },
});
