// The title's painting changes by itself: each of the six is shown for a
// while, then the next fades in over it. A painting is fetched shortly
// before its turn, and kept for the next time round.

(() => {
    // The page comes with the first, in the order the ages follow it.
    const SCENES = ['lantern', 'harbor', 'express', 'terrace', 'thebes', 'rome'];
    // Milliseconds: how long each is shown whole, how long a change takes, and
    // how long before it the painting is fetched.
    const SHOWN = 8000;
    const FADE = 1500;
    const AHEAD = 3000;

    const hero = document.querySelector('.hero');
    const still = matchMedia('(prefers-reduced-motion: reduce)');
    const paintings = [hero.querySelector('picture')];
    let current = 0;
    let onScreen = true;
    let timer = 0;
    // Counts up at every pause, so that what was under way knows to stop.
    let turn = 0;

    const sleep = (time) => new Promise((done) => { timer = setTimeout(done, time); });

    // Made like the first, with the same choice of a wide or a small picture.
    // Built up by hand: a copy would fetch the first one again.
    function painting(index) {
        if (!paintings[index]) {
            const picture = document.createElement('picture');
            const small = document.createElement('source');
            small.media = paintings[0].querySelector('source').media;
            small.srcset = `img/${SCENES[index]}-small.webp`;
            const image = document.createElement('img');
            image.className = 'paint';
            image.alt = '';
            image.fetchPriority = 'low';
            picture.append(small, image);
            image.src = `img/${SCENES[index]}-wide.webp`;
            paintings[index] = picture;
        }
        return paintings[index];
    }

    async function cycle(mine) {
        let next = current;
        for (;;) {
            await sleep(SHOWN - AHEAD);
            if (mine !== turn) return;
            next = (next + 1) % SCENES.length;
            if (next === current) continue;
            const picture = painting(next);
            const image = picture.querySelector('img');
            // One that can't be fetched is passed over, and tried again later.
            const ready = image.decode().then(() => true, () => false);
            await sleep(AHEAD);
            if (!(await ready)) {
                if (next > 0) paintings[next] = undefined;
                continue;
            }
            if (mine !== turn) return;
            // It covers the one before, which goes only once it is hidden.
            const before = paintings[current];
            before.after(picture);
            current = next;
            await image.animate({ opacity: [0, 1] }, { duration: FADE, easing: 'ease-in-out' }).finished;
            before.remove();
            if (mine !== turn) return;
        }
    }

    // Only while someone can see it, and never for who asks for less motion.
    function update() {
        clearTimeout(timer);
        turn += 1;
        if (!document.hidden && onScreen && !still.matches) cycle(turn);
    }

    document.addEventListener('visibilitychange', update);
    still.addEventListener('change', update);
    new IntersectionObserver(([entry]) => {
        onScreen = entry.isIntersecting;
        update();
    }).observe(hero);
})();
