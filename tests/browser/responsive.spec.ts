import { expect, test } from '@playwright/test';

for (const [width, height] of [[280, 300], [340, 420], [430, 620], [600, 620], [800, 850], [1000, 850]]) {
  test(`clipboard layout at ${width}×${height}`, async ({ page }, info) => {
    await page.setViewportSize({ width, height });
    await page.goto('/tests/fixture/');
    const list = page.getByRole('list', { name: 'Clipboard history' });
    await expect(list).toBeVisible();
    const bounds = await page.evaluate(() => {
      const list = document.querySelector('.history-list')!;
      const controls = Array.from(document.querySelectorAll('.titlebar button, .search, footer'));
      return {
        viewportFits: document.documentElement.scrollWidth === innerWidth && document.documentElement.scrollHeight === innerHeight,
        listScrolls: list.scrollHeight > list.clientHeight,
        controlsFit: controls.every((element) => {
          const bounds = element.getBoundingClientRect();
          return bounds.left >= 0 && bounds.right <= innerWidth && bounds.bottom <= innerHeight;
        }),
      };
    });
    expect(bounds).toEqual({ viewportFits: true, listScrolls: true, controlsFit: true });
    await page.screenshot({ path: info.outputPath('clipboard.png') });
    await page.getByRole('button', { name: 'Review the layout', exact: false }).first().click();
    await expect(page.getByRole('heading', { name: 'Prompt preview' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Close preview' })).toBeInViewport();
    await page.screenshot({ path: info.outputPath('preview.png') });
  });
}

test('keyboard, search, cards, preview and item actions', async ({ page }) => {
  await page.goto('/tests/fixture/');
  const search = page.getByRole('searchbox');
  await expect(search).toBeVisible();
  await page.keyboard.press('Control+f');
  await expect(search).toBeFocused();
  await search.fill('tiếng việt');
  await expect(page.getByRole('article', { name: 'Text from Notepad' }).first()).toBeVisible();
  await page.keyboard.press('ArrowDown');
  const item = page.getByRole('button', { name: /Tiếng Việt/ }).first();
  await expect(item).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByText('Copied to clipboard', { exact: true })).toHaveText('Copied to clipboard');
  await page.keyboard.press('Shift+F10');
  await page.getByRole('dialog').getByRole('button', { name: 'Pin', exact: true }).click();
  await page.getByRole('button', { name: 'Pinned', exact: true }).click();
  await expect(page.getByRole('article')).toHaveCount(1);
  await page.getByRole('button', { name: 'Clear search' }).click();
  await page.getByRole('button', { name: 'Images', exact: true }).click();
  await page.getByRole('button', { name: 'Synthetic color swatches' }).first().click();
  await expect(page.getByRole('img', { name: 'Synthetic color swatches' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('heading', { name: 'Image preview' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Files', exact: true }).click();
  await page.getByRole('button', { name: /2 files/ }).first().click();
  await expect(page.getByText('C:\\Synthetic\\sample-notes.txt', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Close preview' }).click();
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await page.getByLabel('Theme').selectOption('light');
  await expect(page.locator('main')).toHaveAttribute('data-theme', 'light');
});

for (const [state, label] of [['empty', 'Your history is empty'], ['loading', 'Loading history'], ['error', 'History unavailable'], ['paused', 'Clipboard capture is paused.'], ['private', 'Private mode']]) {
  test(`history state ${state}`, async ({ page }) => {
    await page.goto(`/tests/fixture/?state=${state}`);
    await expect(page.getByText(label, { exact: true })).toBeVisible();
    if (state !== 'paused') await expect(page.getByRole('article')).toHaveCount(0);
  });
}

test('the normal entry point starts empty', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByText('Your history is empty')).toBeVisible();
  await expect(page.getByRole('article')).toHaveCount(0);
});

test('high contrast, reduced motion and narrow preview focus', async ({ page }) => {
  await page.setViewportSize({ width: 280, height: 300 });
  await page.emulateMedia({ forcedColors: 'active', reducedMotion: 'reduce' });
  await page.goto('/tests/fixture/');
  const item = page.getByRole('button', { name: /Review the layout/ }).first();
  await item.click();
  await expect(page.getByRole('button', { name: 'Close preview' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(item).toBeFocused();
  const contrast = await page.evaluate(() => ({
    forced: matchMedia('(forced-colors: active)').matches,
    reduced: matchMedia('(prefers-reduced-motion: reduce)').matches,
    focus: getComputedStyle(document.activeElement!).outlineStyle,
  }));
  expect(contrast).toEqual({ forced: true, reduced: true, focus: 'solid' });
});
