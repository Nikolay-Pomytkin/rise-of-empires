// First-touch attribution for usage reports: how a visitor reached the
// landing page. Kept in this browser only, and never overwritten once set.
// The game reads it later; this script sends nothing.

(() => {
    try {
        const KEY = 'rise-rts.ref';
        const existing = localStorage.getItem(KEY);
        if (existing) {
            try {
                JSON.parse(existing);
                return;
            } catch {
                // Broken leftover: replace it.
            }
        }

        const params = new URLSearchParams(location.search);
        const cap = (value, max) => String(value || '').trim().slice(0, max);
        const utmSource = cap(params.get('utm_source'), 48) || cap(params.get('ref'), 48);
        const utmCampaign = cap(params.get('utm_campaign'), 48);

        let referrer = '';
        try {
            if (document.referrer) {
                const url = new URL(document.referrer);
                if (url.hostname !== location.hostname) {
                    referrer = url.hostname.toLowerCase().slice(0, 96);
                }
            }
        } catch {
            // Not a URL, or a restricted referrer: skip it.
        }

        if (referrer || utmSource || utmCampaign) {
            localStorage.setItem(
                KEY,
                JSON.stringify({
                    referrer,
                    utm_source: utmSource,
                    utm_campaign: utmCampaign,
                }),
            );
        }
    } catch {
        // Private browsing, or storage turned off.
    }
})();
