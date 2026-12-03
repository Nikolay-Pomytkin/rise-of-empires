// Fill in the download section from the latest GitHub release.
//
// The buttons already point at stable `releases/latest/download/<file>` links,
// so the page works without this script. When the GitHub API answers, this adds
// the version and file sizes, highlights the visitor's platform, and, before
// the first release exists, says so instead of offering dead links.

(() => {
    const REPO = 'Nikolay-Pomytkin/rise-of-empires';
    // Each file's link on the page is marked `data-download="<key>"`.
    const FILES = {
        windows: 'RiseOfEmpires-windows-x64.zip',
        macos: 'RiseOfEmpires-macos-universal.zip',
        linux: 'RiseOfEmpires-linux-x64.tar.gz',
        // A second Linux build, offered as a link in the Linux card's hint.
        'linux-arm64': 'RiseOfEmpires-linux-arm64.tar.gz',
    };
    // The platforms with a card and a button of their own.
    const NAMES = { windows: 'Windows', macos: 'macOS', linux: 'Linux' };

    function detectPlatform() {
        const platform = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '';
        const agent = navigator.userAgent || '';
        // Phones, tablets and Chromebooks can't run the desktop builds.
        if (/Android|iPhone|iPad|iPod|CrOS/i.test(agent) || (navigator.maxTouchPoints > 1 && /Mac/i.test(platform))) {
            return null;
        }
        if (/Win/i.test(platform) || /Windows/i.test(agent)) return 'windows';
        if (/Mac/i.test(platform) || /Mac OS X/i.test(agent)) return 'macos';
        if (/Linux/i.test(platform) || /Linux/i.test(agent)) return 'linux';
        return null;
    }

    function megabytes(bytes) {
        return `${(bytes / (1024 * 1024)).toFixed(0)} MB`;
    }

    // '.zip' or '.tar.gz': everything from the name's first dot.
    function extension(file) {
        return file.slice(file.indexOf('.'));
    }

    function switchOff(link) {
        link.setAttribute('aria-disabled', 'true');
        link.removeAttribute('href');
    }

    const platform = detectPlatform();
    const heroButton = document.getElementById('hero-download');
    if (platform) {
        heroButton.textContent = `Download for ${NAMES[platform]}`;
        document.querySelector(`.download-card[data-platform="${platform}"]`)?.classList.add('detected');
    }

    function noReleaseYet() {
        document.getElementById('download-status').textContent =
            'The first desktop release is on its way. Until then, play in the browser: same game, nothing to install.';
        document.getElementById('release-line').textContent =
            'Play now in your browser · Windows, macOS and Linux coming soon';
        heroButton.textContent = 'Desktop downloads';
        for (const key of Object.keys(FILES)) {
            const link = document.querySelector(`[data-download="${key}"]`);
            switchOff(link);
            // A link inside a sentence keeps its words.
            if (NAMES[key]) link.textContent = `${NAMES[key]}: coming soon`;
            const meta = document.querySelector(`[data-meta="${key}"]`);
            if (meta) meta.textContent = '';
        }
    }

    fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
        headers: { Accept: 'application/vnd.github+json' },
    })
        .then((response) => {
            if (response.status === 404) {
                noReleaseYet();
                return null;
            }
            return response.ok ? response.json() : null;
        })
        .then((release) => {
            if (!release) return;
            const version = release.tag_name || release.name || '';
            const assets = release.assets || [];
            // Only the platforms this release was built for.
            const built = Object.keys(NAMES)
                .filter((key) => assets.some((a) => a.name === FILES[key]))
                .map((key) => NAMES[key]);
            document.getElementById('release-line').textContent = [version, ...built, 'Browser'].join(' · ');
            for (const [key, file] of Object.entries(FILES)) {
                const asset = assets.find((a) => a.name === file);
                const link = document.querySelector(`[data-download="${key}"]`);
                const meta = document.querySelector(`[data-meta="${key}"]`);
                if (!asset) {
                    switchOff(link);
                    if (meta) meta.textContent = `Not in ${version}`;
                    continue;
                }
                link.href = asset.browser_download_url;
                if (meta) meta.textContent = `${version} · ${megabytes(asset.size)} · ${extension(file)}`;
            }
        })
        // Offline or rate-limited: keep the static links.
        .catch(() => {});
})();
