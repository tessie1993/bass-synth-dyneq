// Browser placeholder: replaced by the full browser module.
export function openBrowser(ctx, { category, target } = {}) {
  if (ctx && ctx.toast) ctx.toast('BROWSER');
}

export function closeBrowser() {}
