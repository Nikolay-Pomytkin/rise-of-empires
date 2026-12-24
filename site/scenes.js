// The title's painting: choose another of the six from the strip under it.
// A painting is fetched only once it is chosen, and shown when it is ready.

(() => {
    const strip = document.querySelector('.scenes');
    const painting = document.querySelector('.hero picture');
    const buttons = [...strip.querySelectorAll('[data-scene]')];
    let wanted = '';

    function show(button) {
        const scene = button.dataset.scene;
        wanted = scene;
        for (const other of buttons) other.setAttribute('aria-pressed', String(other === button));
        // A copy with the same choice of a wide or a small picture.
        const next = painting.cloneNode(true);
        const image = next.querySelector('img');
        next.querySelector('source').srcset = `img/${scene}-small.webp`;
        image.src = `img/${scene}-wide.webp`;
        image.decode().then(
            () => {
                // Another may have been chosen while this one was on its way.
                if (wanted === scene) document.querySelector('.hero picture').replaceWith(next);
            },
            () => {},
        );
    }

    for (const button of buttons) button.addEventListener('click', () => show(button));
    // Without this script the strip would do nothing, so it starts hidden.
    strip.classList.add('ready');
})();
