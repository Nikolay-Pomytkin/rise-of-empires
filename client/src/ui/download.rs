//! Downloads from the profile: the account export and individual replays.

/// `name` is a file name chosen by the client, never supplied by the server.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn save(name: &str, _mime: &str, body: &[u8]) -> Result<String, String> {
    let dir = dirs::download_dir()
        .or_else(dirs::home_dir)
        .ok_or("There is no folder to save it in.")?;
    let path = dir.join(name);
    std::fs::write(&path, body).map_err(|err| format!("It could not be saved: {err}."))?;
    Ok(format!("Saved as {}.", path.display()))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn save(name: &str, mime: &str, body: &[u8]) -> Result<String, String> {
    use wasm_bindgen::JsCast;
    let fail = |_| "Your browser would not save it.".to_owned();
    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or("Your browser would not save it.")?;
    let link = document
        .create_element("a")
        .map_err(fail)?
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(|_| "Your browser would not save it.".to_owned())?;
    let bytes = js_sys::Uint8Array::from(body);
    let parts = js_sys::Array::of1(&bytes);
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let blob =
        web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(fail)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(fail)?;
    link.set_href(&url);
    link.set_download(name);
    link.click();
    let _ = web_sys::Url::revoke_object_url(&url);
    Ok(format!("Download started: {name}"))
}
