import { click, openExistingStory } from "../desktop-studio-ui.mjs";

export async function openCampaignChild(browser, root, child) {
  await openExistingStory(browser, root.id);
  await click(await browser.$(`//*[@data-testid="child-issues"]//button[.//span[normalize-space()="${child.name}"]]`));
  await browser.waitUntil(async () => (await (await browser.$('[data-testid="issue-name"]')).getText()).includes(child.name),
    {timeout: 20_000, timeoutMsg: `${child.name} did not open`});
  await click(await browser.$('[role="tab"][aria-label="Details"]'));
}

export async function expectRunWorktreeDetails(browser, root, child, status) {
  await openCampaignChild(browser, root, child);
  const block = await browser.$('[data-testid="worktree-block"]');
  await block.waitUntil(async () => (await block.getText()).includes("Parallel run worktree"),
    {timeout: 30_000, timeoutMsg: `${child.name} has no visible parallel run worktree`});
  await click(await browser.$('aria/Show worktree details'));
  const details = await browser.$('[data-testid="worktree-details"]');
  await details.waitUntil(async () => (await details.getText()).includes(status.path),
    {timeout: 20_000, timeoutMsg: `${child.name} does not show its retained checkout path`});
}

export async function openRunChanges(browser, branch) {
  await click(await browser.$(`aria/View changes on ${branch}`));
  const trigger = await browser.$('aria/Choose checkout');
  await trigger.waitUntil(async () => (await trigger.getText()).includes("Run"),
    {timeout: 20_000, timeoutMsg: "Selected Changes checkout has no Run badge"});
}

export async function expectBothRunOptions(browser, children) {
  await click(await browser.$('aria/Choose checkout'));
  for (const child of children) {
    const option = await browser.$(`//*[@role="option" and contains(@aria-label,"${child.name}")]`);
    await option.waitUntil(async () => await (await option.$('.//span[normalize-space()="Run"]')).isDisplayed(),
      {timeout: 20_000, timeoutMsg: `${child.name} is absent or lacks Run badge in Changes switcher`});
  }
  await click(await browser.$('aria/Choose checkout'));
}

export async function expectQueue(browser, root, expectedTexts) {
  await openExistingStory(browser, root.id);
  const queue = await browser.$('[data-testid="module-merge-queue"]');
  await queue.waitUntil(async () => {
    const text = await queue.getText();
    return expectedTexts.every((expected) => text.includes(expected));
  }, {timeout: 30_000, timeoutMsg: `Root Merge queue did not show ${expectedTexts.join(", ")}`});
}
