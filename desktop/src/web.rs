//! Commands of the web addresses in a terminal's output: thin wrappers over
//! `cli_workspaces::web`, plus the URL parser that Tauri brings along. And what
//! keeps the window on its own page when a link in a PDF is clicked. No
//! address is logged: one can carry a login.

use cli_workspaces::web::{self, WebAddress, WebError, WebLink};
use tauri::plugin::{self, TauriPlugin};
use tauri::{Emitter, Runtime, Url};

use crate::api::{Reply, fail};

/// Keeps the window on its own page. The web view's PDF viewer opens a link in
/// place of the whole window: the workspaces were gone, and so were the
/// sessions when the user went back. The page hears where the link leads
/// (`link-refused`) and shows it.
pub fn stay_on_page<R: Runtime>() -> TauriPlugin<R> {
    plugin::Builder::new("stay-on-page")
        .on_navigation(|webview, url| {
            let ours = is_ours(url);
            if !ours && let Err(err) = webview.emit("link-refused", url.as_str()) {
                tracing::warn!(%err, "couldn't show where a link leads");
            }
            ours
        })
        .build()
}

/// The window's page, as Tauri serves it. Only Windows asks for nothing but the
/// window itself; elsewhere its frames ask too, for a PDF or a page made here.
fn is_ours(url: &Url) -> bool {
    let page = |scheme: &str, host: &str| {
        url.scheme() == scheme
            && url.host_str() == Some(host)
            && url.port().is_none()
            && matches!(url.path(), "" | "/")
    };
    if cfg!(windows) {
        page("http", "tauri.localhost")
    } else {
        page("tauri", "localhost") || matches!(url.scheme(), "asset" | "about")
    }
}

/// What a browser would make of `text`, an address as a program wrote it.
fn look(text: &str) -> web::Result<WebAddress> {
    let url = Url::parse(text).map_err(|_| WebError::Malformed)?;
    WebAddress::new(url.as_str())
}

/// Open `address`, if it's one that `look` gave: what a browser would make
/// something else of isn't what the user read.
fn open(address: &str) -> web::Result<()> {
    if look(address)? != WebAddress::new(address)? {
        return Err(WebError::Malformed);
    }
    web::open(address)
}

/// The web addresses in `text`, one line of what a program printed.
#[tauri::command]
pub async fn web_links(text: String) -> Reply<Vec<WebLink>> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut links = web::links(&text);
    links.retain(|link| look(&String::from_utf16_lossy(&units[link.start..link.end])).is_ok());
    Ok(links)
}

/// What opens for `text`, an address as a program wrote it. Opens nothing.
#[tauri::command]
pub async fn web_address(text: String) -> Reply<WebAddress> {
    look(&text).map_err(fail)
}

/// Open `address`, as `web_address` gave it, in the user's browser.
#[tauri::command]
pub async fn open_web_address(address: String) -> Reply<()> {
    // A browser that isn't running yet takes a while to start.
    tauri::async_runtime::spawn_blocking(move || open(&address))
        .await
        .map_err(fail)?
        .map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the menu shows for `text`: the address, and the letters of its host.
    fn shown(text: &str) -> (String, Option<String>) {
        let shown = serde_json::to_value(look(text).unwrap()).unwrap();
        let part = |name: &str| shown[name].as_str().map(str::to_owned);
        (part("address").unwrap(), part("letters"))
    }

    #[test]
    fn an_address_is_shown_as_it_opens() {
        for (text, expected) in [
            ("HTTPS://A.com", "https://a.com/"),
            ("http://localhost:5173", "http://localhost:5173/"),
            ("https://a.com/Hà", "https://a.com/H%C3%A0"),
            // Nothing in it is invisible, or turns the rest around.
            ("https://a.com/\u{202e}moc", "https://a.com/%E2%80%AEmoc"),
            ("https://a.com/\u{200b}x", "https://a.com/%E2%80%8Bx"),
            ("https://a.com/x y", "https://a.com/x%20y"),
            ("https://a.c\tom/\n", "https://a.com/"),
            // What a browser takes for something else than a person does.
            (r"https://a.com\@b.example", "https://a.com/@b.example"),
            ("http://2130706433/", "http://127.0.0.1/"),
            // Nor can it end the quotes that Windows puts around it.
            (r#"https://a.com/?a="b"\"#, "https://a.com/?a=%22b%22%5C"),
            (
                "https://a.com/{x}|^`?{x}|^`#{x}|^`",
                "https://a.com/%7Bx%7D%7C%5E%60?%7Bx%7D%7C%5E%60#%7Bx%7D%7C%5E%60",
            ),
        ] {
            assert_eq!(shown(text), (expected.to_owned(), None), "{text}");
        }
    }

    #[test]
    fn letters_that_look_like_others_are_shown_for_what_they_are() {
        let expected = (
            "https://xn--pple-43d.com/".to_owned(),
            Some("\u{430}pple.com".to_owned()),
        );
        assert_eq!(shown("https://\u{430}pple.com"), expected);
        assert_eq!(shown("https://xn--pple-43d.com"), expected);
    }

    #[test]
    fn what_a_browser_cant_open_is_no_link() {
        for text in ["file:///c:/x", "ms-settings:", "mailto:me@a.com"] {
            assert_eq!(look(text), Err(WebError::NotWeb), "{text}");
        }
        for text in ["https://", "https://a b/", "https://a.com:x/", "x"] {
            assert_eq!(look(text), Err(WebError::Malformed), "{text}");
        }
        let line = "https://$HOST:$PORT/ and https://a.com/x".to_owned();
        let links = tauri::async_runtime::block_on(web_links(line)).unwrap();
        let links: Vec<_> = links.iter().map(|link| (link.start, link.end)).collect();
        assert_eq!(links, [(25, 40)]);
    }

    #[test]
    fn the_window_goes_nowhere_but_to_its_own_page() {
        let ours = |text: &str| is_ours(&Url::parse(text).unwrap());
        if cfg!(windows) {
            assert!(ours("http://tauri.localhost/"));
        } else {
            for text in ["tauri://localhost", "tauri://localhost/", "about:srcdoc"] {
                assert!(ours(text), "{text}");
            }
            assert!(ours("asset://localhost/doc.pdf"), "the PDF in its frame");
        }
        for text in [
            "https://example.com/",
            "http://localhost:5173/",
            "http://asset.localhost/doc.pdf",
            "file:///c:/x.html",
            "mailto:me@a.com",
            // Someone else's, or a part of the page without the rest.
            "http://tauri.localhost:8080/",
            "http://tauri.localhost.example.com/",
            "http://tauri.localhost/style.css",
        ] {
            assert!(!ours(text), "{text}");
        }
    }

    #[test]
    fn the_page_cant_open_anything_but_a_web_address() {
        for text in [
            "file:///c:/none.exe",
            "none.exe",
            "https://a.com/\" -x",
            // Not what the menu would show for them.
            "http://2130706433/",
            "https://a.com/x/../y",
            "https://a.com",
        ] {
            let result = tauri::async_runtime::block_on(open_web_address(text.to_owned()));
            assert!(result.is_err(), "{text}");
        }
    }
}
