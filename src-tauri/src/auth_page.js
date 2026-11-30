(() => {
  const form = document.querySelector('form');
  if (!form) return;
  const password = document.getElementById('password');
  const toggle = document.getElementById('toggle-password');
  const status = document.getElementById('submit-status');
  const submit = form.querySelector('[type="submit"]');
  const label = submit.textContent;
  const reset = () => {
    password.type = 'password';
    toggle.textContent = '显示';
    toggle.setAttribute('aria-label', '显示密码');
    toggle.setAttribute('aria-pressed', 'false');
    form.removeAttribute('aria-busy');
    status.textContent = '';
    submit.textContent = label;
  };
  toggle.hidden = false;
  toggle.addEventListener('click', () => {
    const visible = password.type === 'password';
    password.type = visible ? 'text' : 'password';
    toggle.textContent = visible ? '隐藏' : '显示';
    toggle.setAttribute('aria-label', visible ? '隐藏密码' : '显示密码');
    toggle.setAttribute('aria-pressed', String(visible));
  });
  // Native submit fires only after constraint validation; never disable fields
  // or intercept navigation. A stalled/cancelled request can be submitted again.
  form.addEventListener('submit', () => {
    // A form's explicit action otherwise drops the workspace fragment before
    // the 303 can inherit it. Preserve only this fixed UI selector, never next,
    // credentials, arbitrary hashes, or a client-controlled destination.
    if (typeof location !== 'undefined' && location.hash === '#suixiang-shares' && document.getElementById('username')) {
      const action = new URL(form.action, location.href);
      if (action.origin === location.origin) {
        action.hash = 'suixiang-shares';
        form.action = action.href;
      }
    }
    password.type = 'password';
    toggle.textContent = '显示';
    toggle.setAttribute('aria-label', '显示密码');
    toggle.setAttribute('aria-pressed', 'false');
    form.setAttribute('aria-busy', 'true');
    submit.textContent = '正在验证…';
    status.textContent = '正在验证，请稍候。若未跳转，可重新提交。';
  });
  form.addEventListener('input', () => {
    form.removeAttribute('aria-busy');
    status.textContent = '';
    submit.textContent = label;
  });
  window.addEventListener('pageshow', (event) => {
    // Do not leave a revealed or restored password in a history snapshot.
    if (event.persisted) password.value = '';
    reset();
  });
  window.addEventListener('pagehide', () => { password.value = ''; reset(); });
})();
