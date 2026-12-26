const panel = document.querySelector('#panel');
const context = panel.getContext('2d');
const image = context.createImageData(panel.width, panel.height);
const message = document.querySelector('#message');
const keys = {
  ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right',
  PageUp: 'left', PageDown: 'right', Enter: 'ok', Escape: 'back',
};
const shortcuts = { KeyL: 'light', KeyR: 'refresh' };
const screenNames = {
  HOME: 'Главная', LIBRARY: 'Библиотека', READER: 'Чтение', SEARCH: 'Поиск',
  NOTES: 'Заметки', SETTINGS: 'Настройки', FILES: 'Файлы', NETWORK: 'Сеть',
  REMOTE: 'Доступ', SYSTEM: 'Система', DIAGNOSTICS: 'Диагностика',
  FIRMWARE: 'Прошивка', DEVELOPER: 'Режим разработчика',
};
let busy = false;

async function update(event) {
  if (busy) return;
  busy = true;
  try {
    const response = event === undefined
      ? await fetch('/frame')
      : await fetch('/input', { method: 'POST', body: event });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);

    const [screen, page, pages, brightness] = response.headers.get('X-Reader-Frame').split(' ');
    const pixels = new Uint8Array(await response.arrayBuffer());
    if (pixels.length !== panel.width * panel.height) throw new Error('неполный кадр');

    for (let index = 0; index < pixels.length; index++) {
      const offset = index * 4;
      image.data[offset] = pixels[index];
      image.data[offset + 1] = pixels[index];
      image.data[offset + 2] = pixels[index];
      image.data[offset + 3] = 255;
    }
    context.putImageData(image, 0, 0);
    panel.classList.toggle('is-lit', Number(brightness) > 0);
    const pageLabel = page === '0' ? '' : `, страница ${page} из ${pages}`;
    panel.setAttribute('aria-label', `Сенсорный экран · ${screenNames[screen] ?? screen}${pageLabel}`);
    message.textContent = '';
  } catch (error) {
    message.textContent = `Связь с читалкой прервана (${error.message}).`;
  } finally {
    busy = false;
  }
}

panel.addEventListener('pointerup', (event) => {
  if (!event.isPrimary || event.button !== 0) return;
  const rect = panel.getBoundingClientRect();
  const x = Math.floor((event.clientX - rect.left) * panel.width / rect.width);
  const y = Math.floor((event.clientY - rect.top) * panel.height / rect.height);
  if (x >= 0 && x < panel.width && y >= 0 && y < panel.height) update(`tap ${x} ${y}`);
});

document.querySelector('#back').addEventListener('click', () => update('back'));

document.addEventListener('keydown', (event) => {
  if (event.altKey || event.ctrlKey || event.metaKey || event.isComposing) return;
  if (event.key === 'Enter' && event.target instanceof HTMLButtonElement) return;
  const key = Object.hasOwn(keys, event.key) ? keys[event.key] : shortcuts[event.code];
  if (!key) return;
  event.preventDefault();
  update(key);
});

update();
