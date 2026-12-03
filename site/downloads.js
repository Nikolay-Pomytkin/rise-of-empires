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

    // An ARM Linux computer (a Raspberry Pi, an ARM laptop), as far as the
    // browser says: in the user agent or platform on Firefox and most
    // Chromium builds.
    function armLinux() {
        const platform = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '';
        return /aarch64|arm64|armv8|armv7/i.test(`${platform} ${navigator.userAgent || ''}`);
    }

    // On an ARM Linux computer the Linux card's button offers the ARM64
    // build, and its hint the x64 one, instead of the other way round.
    let swapped = false;
    function preferArmLinux() {
        if (swapped) return;
        swapped = true;
        [FILES.linux, FILES['linux-arm64']] = [FILES['linux-arm64'], FILES.linux];
        const button = document.querySelector('[data-download="linux"]');
        const other = document.querySelector('[data-download="linux-arm64"]');
        if (button) {
            button.href = `https://github.com/${REPO}/releases/latest/download/${FILES.linux}`;
            button.textContent = 'Download for Linux (ARM64)';
        }
        if (other) {
            other.href = `https://github.com/${REPO}/releases/latest/download/${FILES['linux-arm64']}`;
            other.textContent = 'x64 build';
            const before = other.previousSibling;
            if (before && before.nodeType === Node.TEXT_NODE) {
                before.textContent = before.textContent.replace('On an ARM computer', 'On an Intel or AMD computer');
            }
        }
        if (heroButton.textContent.startsWith('Download for Linux')) heroButton.textContent = 'Download for Linux (ARM64)';
    }

    const platform = detectPlatform();
    const heroButton = document.getElementById('hero-download');
    if (platform) {
        heroButton.textContent = `Download for ${NAMES[platform]}`;
        document.querySelector(`.download-card[data-platform="${platform}"]`)?.classList.add('detected');
    }
    if (platform === 'linux' && armLinux()) preferArmLinux();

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

    // Chromium can say for sure, though not at once.
    const architecture =
        platform === 'linux' && !swapped && navigator.userAgentData && navigator.userAgentData.getHighEntropyValues
            ? navigator.userAgentData
                  .getHighEntropyValues(['architecture'])
                  .then((values) => {
                      if (values.architecture === 'arm') preferArmLinux();
                  })
                  .catch(() => {})
            : Promise.resolve();

    architecture.then(() => fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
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
        .catch(() => {}));
})();
