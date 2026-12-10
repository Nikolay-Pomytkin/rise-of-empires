// The link in a sign-in email is this page with the code after the `#`,
// which a browser never sends to any server. If this browser is the one
// that asked for the code (the browser game left a note of it here, and
// its own key: the game at /play/ and this page share their storage),
// the page finishes the sign-in itself, for this browser's game only.
// The game keeps the note for as long as the code works (ten minutes),
// whatever else the player does in it meanwhile, and notices when this
// page takes the note away. Anywhere else the page shows the code to
// type in: a link never signs in a copy of the game other than the one
// it is opened beside.
//
// The key goes to the game's own server and nowhere else, whatever the note
// says: the note is only something left in this browser's storage, and the
// key is all it takes to read and change a player's account. The same
// address is in `connect-src` in site/_headers and in the game
// (`DEFAULT_SERVER_URL`, client/src/net.rs); a site built for another server
// (`RISE_SERVER_URL`) changes all three.
(function () {
    var SERVER = 'https://server.rise-of-empires.com';
    var CODE_SECONDS = 600;
    // Trying the site on this machine, beside a server on this machine.
    var here = /^(localhost|127\.0\.0\.1)$/.test(location.hostname);
    function ours(server) {
        server = server.replace(/\/+$/, '');
        return server === SERVER
            || (here && /^http:\/\/(localhost|127\.0\.0\.1)(:\d+)?$/.test(server));
    }
    var status = document.getElementById('status');
    var codeBox = document.getElementById('code');
    var hint = document.getElementById('hint');
    var actions = document.getElementById('actions');
    var code = (location.hash.slice(1).match(/^\d{6}$/) || [])[0];
    if (!code) {
        status.textContent = 'This link has no sign-in code in it. Ask the game for a new one.';
        status.classList.add('error');
        hint.hidden = true;
        return;
    }
    codeBox.textContent = code;
    codeBox.hidden = false;

    function read(name) {
        try { return window.localStorage.getItem(name); } catch (e) { return null; }
    }
    var key = read('rise-rts.account');
    var pending = null;
    try { pending = JSON.parse(read('rise-rts.signin') || 'null'); } catch (e) { pending = null; }
    var asked = pending && typeof pending.email === 'string' && typeof pending.server === 'string'
        && ours(pending.server)
        && typeof pending.at === 'number' && Date.now() / 1000 - pending.at < CODE_SECONDS;
    if (!key || !/^[0-9a-f]{64}$/.test(key) || !asked) {
        // Not the browser the code was asked for in (the downloaded
        // game, another browser), or the code is too old to work.
        hint.textContent = 'This browser is not where the code was asked for, so the link '
            + 'cannot sign you in by itself. The code works for ten minutes, on the copy '
            + 'of the game that asked for it.';
        return;
    }

    status.textContent = 'Signing in ' + pending.email + '…';
    hint.hidden = true;
    fetch(pending.server.replace(/\/+$/, '') + '/account/signin/finish', {
        method: 'POST',
        headers: { 'Authorization': 'Bearer ' + key, 'Content-Type': 'application/json' },
        body: JSON.stringify({ email: pending.email, code: code })
    }).then(function (response) {
        if (response.ok) {
            // The game notices the note is gone and asks the server.
            try { window.localStorage.removeItem('rise-rts.signin'); } catch (e) { /* kept */ }
            status.textContent = 'Signed in as ' + pending.email + '. Your match history now follows this address.';
            codeBox.hidden = true;
            hint.textContent = 'The game has signed in too: close this tab and go back to it.';
            hint.hidden = false;
            actions.hidden = false;
            return;
        }
        // The server would refuse the code typed into the game too.
        return response.json().then(function (answer) {
            return answer && answer.message ? answer.message : 'The server refused the code.';
        }, function () {
            return 'The server refused the code.';
        }).then(function (why) {
            status.textContent = why;
            status.classList.add('error');
            codeBox.hidden = true;
        });
    }, function () {
        status.textContent = 'Could not reach the server. You can still type the code into the game:';
        status.classList.add('error');
        hint.hidden = false;
    });
})();
