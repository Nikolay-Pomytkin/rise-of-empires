// The painting and the match stay put until the visitor switches views.
(() => {
  const el = (selector) => document.querySelector(selector);
  const preview = el('.preview');
  preview.hidden = false;
  preview.addEventListener('click', () => {
    const playing = el('.hero').classList.toggle('playing');
    el('.fleet').setAttribute('aria-hidden', String(!playing));
  });

  const screen = el('#screen');
  const label = el('#plate-label');
  const title = el('#plate-title');
  const detail = el('#plate-text');
  const link = el('#plate-link');
  const frame = el('.frame');
  const dialog = el('#screenshots');
  const shots = [
    {
      src: screen.src,
      alt: screen.alt,
      label: label.textContent,
      title: title.textContent,
      detail: detail.textContent,
      href: link.href,
      link: link.textContent,
    },
    {
      src: 'img/crossing.webp',
      alt: 'Blue soldiers row toward spearmen waiting on the riverbank.',
      label: 'In play / River crossing',
      title: 'Cross under fire',
      detail:
        'Build a dockyard and your troops can row to the far bank. Will you land in front of the spearmen or look for an opening downstream?',
      href: 'wiki/maps.html',
      link: 'Explore the maps',
    },
    {
      src: 'img/gate.webp',
      alt: 'Red soldiers and trebuchets face defenders behind a wall and a burning castle.',
      label: 'In play / Siege',
      title: 'Hold the gate',
      detail:
        'Mark two points and your citizens build a wall between them. Where a road cuts through it, a gate appears. Fit arrow slits before the siege engines arrive.',
      href: 'wiki/combat.html',
      link: 'Read the combat guide',
    },
    {
      src: 'img/night.webp',
      alt: 'A snow-covered city at night with the Taj Mahal beside lit streets.',
      label: 'In play / Modern Age',
      title: 'A wonder in the snow',
      detail:
        'Only one empire can build the Taj Mahal. If a rival finishes it first, you can still take the city. In a Wonders match, holding six wonders wins the game.',
      href: 'wiki/victory.html',
      link: 'Four ways to win',
    },
  ];
  let index = 0;

  function changePlate(by) {
    index = (index + by + shots.length) % shots.length;
    const shot = shots[index];
    screen.src = frame.href = shot.src;
    screen.alt = shot.alt;
    label.textContent = shot.label;
    title.textContent = shot.title;
    detail.textContent = shot.detail;
    link.href = shot.href;
    link.textContent = shot.link;
    el('#count').textContent = [index + 1, shots.length].map((n) => String(n).padStart(2, '0')).join(' / ');
    if (dialog.open) showDetail();
  }

  function showDetail() {
    const image = dialog.querySelector('img');
    image.src = screen.src;
    image.alt = screen.alt;
    el('#caption').textContent = title.textContent;
  }
  el('.plates').hidden = false;
  el('.previous').addEventListener('click', () => changePlate(-1));
  el('.next').addEventListener('click', () => changePlate(1));
  if (dialog.showModal) {
    frame.addEventListener('click', (event) => {
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      event.preventDefault();
      showDetail();
      dialog.showModal();
    });
    dialog.addEventListener('click', (event) => {
      if (event.target === dialog) dialog.close();
    });
    dialog.addEventListener('keydown', (event) => {
      if (event.key === 'ArrowLeft') changePlate(-1);
      if (event.key === 'ArrowRight') changePlate(1);
    });
  }

  const copy = el('#copy');
  copy.hidden = false;
  copy.addEventListener('click', async () => {
    const url = el('link[rel=canonical]').href;
    try {
      await navigator.clipboard.writeText(url);
      copy.textContent = 'Link copied';
      setTimeout(() => {
        copy.textContent = 'Copy link for desktop';
      }, 3000);
    } catch {
      const address = document.createElement('span');
      address.textContent = url;
      address.style.userSelect = 'all';
      copy.replaceWith(address);
    }
  });
})();

// The initial Cavalry progression also works without JavaScript.
(() => {
  const picker = document.querySelector('.choose');
  const button = picker.querySelector('#branch');
  const menu = picker.querySelector('#unit-lines');
  const options = [...menu.children];
  const columnSize = Math.ceil(options.length / 2);
  menu.style.setProperty('--rows', columnSize);
  const rows = document.querySelectorAll('.progression li');
  const icon = name => 'play/assets/sprites/unit_icons/' + name.toLowerCase().replace(/[ -]/g, '_') + '.png';
  let selected = menu.querySelector('[aria-selected=true]');

  function close() {
    menu.hidden = true;
    button.setAttribute('aria-expanded', 'false');
  }

  // The ribbon can sit right at the bottom of the first screen.
  function place() {
    if (menu.hidden) return;
    const { top, bottom } = picker.getBoundingClientRect();
    const below = window.innerHeight - bottom;
    const above = top > below && below < menu.scrollHeight + 20;
    menu.classList.toggle('above', above);
    menu.style.maxHeight = Math.max(0, (above ? top : below) - 20) + 'px';
  }

  function open() {
    menu.hidden = false;
    button.setAttribute('aria-expanded', 'true');
    place();
    selected.focus();
  }

  for (const option of options) {
    const names = option.dataset.units.split('|');
    const portrait = new Image(32, 32);
    portrait.alt = '';
    portrait.loading = 'lazy';
    portrait.src = icon(names.find(Boolean));
    option.prepend(portrait);
    option.tabIndex = -1;
    option.setAttribute('aria-selected', String(option === selected));
    option.addEventListener('click', () => {
      selected.setAttribute('aria-selected', 'false');
      selected = option;
      selected.setAttribute('aria-selected', 'true');
      picker.querySelector('#branch-name').textContent = option.textContent;
      rows.forEach((row, i) => {
        row.hidden = !names[i];
        if (row.hidden) return;
        row.querySelector('b').textContent = names[i];
        row.querySelector('img').src = icon(names[i]);
      });
      close();
      button.focus({ preventScroll: true });
    });
  }

  button.disabled = false;
  button.addEventListener('click', () => menu.hidden ? open() : close());
  picker.addEventListener('keydown', event => {
    const key = event.key;
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (menu.hidden) {
      if (key === 'ArrowDown' || key === 'ArrowUp') {
        event.preventDefault();
        open();
      }
      return;
    }
    if (key === 'Escape' || key === 'Tab') {
      close();
      button.focus();
      return;
    }
    const current = options.indexOf(event.target);
    let next;
    if (key === 'Home') next = 0;
    else if (key === 'End') next = options.length - 1;
    else if (key === 'ArrowDown') next = (current + 1) % options.length;
    else if (key === 'ArrowUp') next = (current + options.length - 1) % options.length;
    else if (key === 'ArrowLeft' || key === 'ArrowRight') {
      if (getComputedStyle(menu).display !== 'grid') return;
      next = current + (key === 'ArrowLeft' ? -columnSize : columnSize);
    } else if (/^[a-z]$/i.test(key)) {
      const matches = option => option.textContent[0].toLowerCase() === key.toLowerCase();
      next = options.findIndex((option, i) => i > current && matches(option));
      if (next < 0) next = options.findIndex(matches);
    } else return;
    event.preventDefault();
    options[next]?.focus();
  });
  document.addEventListener('pointerdown', event => {
    if (!menu.hidden && !picker.contains(event.target)) close();
  });
  window.addEventListener('resize', place);
})();

// A country name always links to its guide. The portraits preview the
// bonuses without changing the player's match settings.
(() => {
  const section = document.getElementById('empires');
  const rail = section.querySelector('.leader-rail');
  const choices = [...rail.querySelectorAll('input[name=ruler]')];
  const feature = section.querySelector('.leader-spotlight');
  const compare = feature.querySelector('.leader-realm');
  const dialog = section.querySelector('#leader-comparison');
  const selected = () => choices.find((choice) => choice.checked);

  function show(choice) {
    const leader = choice.closest('label');
    const pair = leader.closest('.leader-pair');
    for (const scene of section.querySelectorAll('picture')) {
      scene.classList.toggle('active', scene.dataset.scene === pair.dataset.scene);
    }
    compare.textContent = pair.dataset.realm;
    compare.setAttribute('aria-label', 'Compare both leaders of the ' + pair.dataset.realm);
    feature.querySelector('h3').textContent = leader.querySelector('img').alt;
    feature.querySelector('p').textContent = leader.dataset.bonus;

    // Center the pair in the horizontal strip without scrolling the page.
    const item = pair.getBoundingClientRect();
    const bounds = rail.getBoundingClientRect();
    if (item.left < bounds.left || item.right > bounds.right) {
      rail.scrollBy({ left: item.left + item.width / 2 - bounds.left - bounds.width / 2 });
    }
  }

  rail.addEventListener('change', (event) => show(event.target));
  function step(by) {
    choices[(choices.indexOf(selected()) + by + choices.length) % choices.length].click();
  }
  feature.querySelector('.leader-prev').addEventListener('click', () => step(-1));
  feature.querySelector('.leader-next').addEventListener('click', () => step(1));

  compare.addEventListener('click', () => {
    const pair = selected().closest('.leader-pair');
    const guide = pair.querySelector('a').href;
    if (!dialog.showModal) {
      location.href = guide;
      return;
    }
    dialog.querySelector('#leader-heading').textContent = pair.dataset.realm;
    dialog.querySelector('.leader-shared').textContent = pair.dataset.shared;
    dialog.querySelector('a').href = guide;
    const columns = dialog.querySelectorAll('article');
    pair.querySelectorAll('label').forEach((leader, index) => {
      const image = leader.querySelector('img');
      const card = columns[index];
      card.querySelector('img').src = image.src;
      card.querySelector('h4').textContent = image.alt;
      card.querySelector('em').textContent = leader.dataset.title;
      card.querySelector('p').textContent = leader.dataset.bonus;
    });
    dialog.showModal();
    dialog.scrollTop = 0;
  });
  dialog.addEventListener('click', (event) => {
    if (event.target !== dialog) return;
    const rect = dialog.getBoundingClientRect();
    if (
      event.clientX < rect.left ||
      event.clientX > rect.right ||
      event.clientY < rect.top ||
      event.clientY > rect.bottom
    )
      dialog.close();
  });

  feature.hidden = false;
  rail.classList.add('interactive');
  show(selected());
})();
