import { afterEach, expect, it, vi } from 'vitest';
import { fireEvent, waitFor } from '@testing-library/dom';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { Menu } from '../../vela-chart/vendor/vela-0.8.4/src/ui/components/menu/view';

let menu;
afterEach(() => { menu?.destroy(); document.body.replaceChildren(); vi.unstubAllGlobals(); });

it('keeps the real menu positioner above the plot after hover projection and selects all chart types', async () => {
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
  vi.stubGlobal('CSS', { escape: value => value.replace(/[^a-zA-Z0-9_-]/g, '\\$&') });
  vi.stubGlobal('PointerEvent', class extends MouseEvent {
    constructor(type, init = {}) { super(type, init); this.pointerType = init.pointerType ?? 'mouse'; }
  });
  const sheet = document.createElement('style');
  sheet.textContent = readFileSync(resolve('vela-chart/src/embedded.css'), 'utf8');
  document.body.append(sheet);
  const host = document.createElement('div'); host.className = 'vela-ui';
  host.style.setProperty('--vela-z-menu', '50'); document.body.append(host);
  const trigger = document.createElement('button'); host.append(trigger);
  const select = vi.fn();
  const ids = ['candles', 'bars', 'line', 'area', 'baseline', 'heikinashi'];
  menu = new Menu({ trigger, host, triggerId: 'test-style-menu', items: ids.map(id => ({ id, label: id })), onSelect: select });
  for (const id of ids) {
    menu.open();
    await waitFor(() => expect(trigger.getAttribute('aria-expanded')).toBe('true'));
    const row = host.querySelector(`[data-vei-id="${id}"]`);
    fireEvent.pointerMove(row, { pointerType: 'mouse' });
    await waitFor(() => expect(row.hasAttribute('data-highlighted')).toBe(true));
    // Zag re-projects positioner.style on hover, dropping its imperative inline z-index.
    // The embedded stylesheet must keep this isolated layer above the plot regardless.
    const positioner = row.closest('[data-part="positioner"]');
    expect(getComputedStyle(positioner).zIndex).not.toMatch(/^(auto|)$/);
    fireEvent.click(row);
    await waitFor(() => expect(select).toHaveBeenLastCalledWith(id));
    await waitFor(() => expect(trigger.getAttribute('aria-expanded')).toBe('false'));
  }
  expect(select.mock.calls.map(([id]) => id)).toEqual(ids);
});
