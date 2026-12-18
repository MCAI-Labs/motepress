(() => {
  if (location.origin !== 'https://mp.weixin.qq.com' || location.pathname !== '/cgi-bin/home') return '';
  const visible = (root, selector) => [...root.querySelectorAll(selector)]
    .filter(el => el.getClientRects().length && el.checkVisibility({visibilityProperty:true, opacityProperty:true}));
  const text = el => el.innerText.trim().replace(/\s+/g,' ');
  const single = (root, selector) => {
    const matches = visible(root, selector);
    return matches.length === 1 ? text(matches[0]) : '';
  };
  const names = visible(document, '.appmsg_account_name,.acount_box-nickname,.account_nickname,.weui-desktop-account__nickname,.weui-desktop_name').map(text);
  if (!names[0] || names.some(name => name !== names[0])) return '';
  const rows = visible(document, '.js_send_list.weui-desktop-timer__list > li').map(row => ({
    title: single(row, '.weui-desktop-mass-appmsg__title'),
    at: single(row, '.weui-desktop-mass__time'),
    status: single(row, '.weui-desktop-mass__status_text')
  }));
  return JSON.stringify({brand:names[0], rows});
})()
