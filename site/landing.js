// The painting and the match stay put until the visitor switches views.
(() => {
  const el = (selector) => document.querySelector(selector);
  const preview = el('.preview');
  preview.hidden = false;
  preview.addEventListener('click', () => {
    const playing = el('.hero').classList.toggle('playing');
    el('.fleet').setAttribute('aria-hidden', String(!playing));
  });

  // The first line is also the no-script version. Native selects may
  // restore a previous choice when the visitor comes back from the game.
  const units = {
    Cavalry: ['Horseman', 'Knight', 'Cuirassier', 'Tank'],
    Infantry: ['Hoplite', 'Pikeman', 'Fusilier', 'Infantry'],
    Warships: ['Trireme', 'Galley', 'Ironclad', 'Destroyer'],
  };
  const branch = el('#branch');
  function updateUnits() {
    document.querySelectorAll('.progression li').forEach((row, i) => {
      const name = units[branch.value][i];
      row.querySelector('b').textContent = name;
      row.querySelector('img').src = 'play/assets/sprites/unit_icons/' + name.toLowerCase() + '.png';
    });
  }
  branch.disabled = false;
  branch.addEventListener('change', updateUnits);
  window.addEventListener('pageshow', updateUnits);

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
