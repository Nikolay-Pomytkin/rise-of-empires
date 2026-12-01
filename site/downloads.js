// Fill in the download section from the latest GitHub release.
//
// The buttons already point at stable `releases/latest/download/<file>` links,
// so the page works without this script. When the GitHub API answers, this adds
// the version and file sizes, highlights the visitor's platform, and, before
// the first release exists, says so instead of offering dead links.

(() => {
    const REPO = 'Nikolay-Pomytkin/rise-of-empires';
    const FILES = {
        windows: 'RiseOfEmpires-windows-x64.zip',
        macos: 'RiseOfEmpires-macos-universal.zip',
    };
    const NAMES = { windows: 'Windows', macos: 'macOS' };

    function detectPlatform() {
        const platform = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '';
        const agent = navigator.userAgent || '';
        // Phones and tablets can't run the desktop builds.
        if (/Android|iPhone|iPad|iPod/i.test(agent) || (navigator.maxTouchPoints > 1 && /Mac/i.test(platform))) {
            return null;
        }
        if (/Win/i.test(platform) || /Windows/i.test(agent)) return 'windows';
        if (/Mac/i.test(platform) || /Mac OS X/i.test(agent)) return 'macos';
        return null;
    }

    function megabytes(bytes) {
        return `${(bytes / (1024 * 1024)).toFixed(0)} MB`;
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
        document.getElementById('release-line').textContent = 'Play now in your browser · Windows and macOS coming soon';
        heroButton.textContent = 'Desktop downloads';
        for (const key of Object.keys(FILES)) {
            const button = document.querySelector(`[data-download="${key}"]`);
            button.setAttribute('aria-disabled', 'true');
            button.removeAttribute('href');
            button.textContent = `${NAMES[key]}: coming soon`;
            document.querySelector(`[data-meta="${key}"]`).textContent = '';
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
            document.getElementById('release-line').textContent = `${version} · Windows · macOS · Browser`;
            for (const [key, file] of Object.entries(FILES)) {
                const asset = (release.assets || []).find((a) => a.name === file);
                const button = document.querySelector(`[data-download="${key}"]`);
                const meta = document.querySelector(`[data-meta="${key}"]`);
                if (!asset) {
                    button.setAttribute('aria-disabled', 'true');
                    button.removeAttribute('href');
                    meta.textContent = `Not in ${version}`;
                    continue;
                }
                button.href = asset.browser_download_url;
                meta.textContent = `${version} · ${megabytes(asset.size)} · .zip`;
            }
        })
        // Offline or rate-limited: keep the static links.
        .catch(() => {});
})();
