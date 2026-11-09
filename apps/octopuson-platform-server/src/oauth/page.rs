//! The consent page an assistant's sign-in shows, and the page for a connection that cannot
//! go on. Plain HTML with no script, in the visitor's language (Turkish, English, German or
//! Spanish, from `Accept-Language`).

use std::fmt::Write as _;

use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// The texts of one language. `{name}`, `{host}`, `{where}` and `{email}` are filled in.
pub struct Texts {
    lang: &'static str,
    title: &'static str,
    heading: &'static str,
    verified: &'static str,
    unverified: &'static str,
    returns_web: &'static str,
    returns_local: &'static str,
    local_warning: &'static str,
    account: &'static str,
    can: &'static str,
    can_read: &'static str,
    can_change: &'static str,
    can_spend: &'static str,
    later: &'static str,
    allow: &'static str,
    deny: &'static str,
    failed: &'static str,
    /// The assistant is not registered here.
    pub unknown: &'static str,
    /// Its return address is not one it registered.
    pub bad_redirect: &'static str,
    /// The page waited too long, or was used already.
    pub expired: &'static str,
    /// Its description could not be read.
    pub document: &'static str,
    /// The request is not one we answer.
    pub invalid: &'static str,
    /// The account is not signed in to OctopusOn SEO on the server any more.
    pub signed_out: &'static str,
    /// The question above the workspaces.
    workspace_pick: &'static str,
    /// The account's own workspace in that list.
    pub own_workspace: &'static str,
}

const TR: Texts = Texts {
    lang: "tr",
    title: "Asistan bağlama",
    heading: "{name}, GEO-SEO Platform hesabınızı kullanmak istiyor",
    verified: "Doğrulanmış adres: {host}",
    unverified: "Bu uygulama kendine “{name}” diyor; bu adı doğrulayamıyoruz.",
    returns_web: "Seçiminizden sonra {host} adresine dönersiniz.",
    returns_local: "Seçiminizden sonra bu bilgisayardaki bir programa dönersiniz ({where}).",
    local_warning: "Yalnızca bağlantıyı şu anda bu bilgisayarda kendiniz başlattıysanız izin verin.",
    account: "Hesap: {email}",
    can: "İzin verirseniz:",
    can_read: "projelerinizi ve verilerini platformun araçlarıyla okuyabilir;",
    can_change: "anahtar kelime ekleyebilir, kontrol başlatabilir ve araçların izin verdiği ayarları değiştirebilir;",
    can_spend: "ücretli veriyi ancak siz sohbette fiyatı onayladıktan sonra alabilir (OctopusOn SEO kredinizden ya da kendi anahtarlarınızdan ödenir).",
    later: "Bağlantıyı istediğiniz zaman Ayarlar → AI asistanları bölümünden kaldırabilirsiniz.",
    allow: "İzin ver",
    deny: "Vazgeç",
    failed: "Bu bağlantı sürdürülemiyor",
    unknown: "Bu asistanı tanımıyoruz. Asistandaki bağlantıyı silip yeniden ekleyin.",
    bad_redirect: "Asistan, kaydettirmediği bir adrese dönmek istedi.",
    expired: "Bu sayfanın süresi doldu ya da zaten kullanıldı. Bağlantıyı asistanda yeniden başlatın.",
    document: "Asistanın tanımı okunamadı: {reason}",
    invalid: "Asistanın isteği geçerli değil ({reason}). Asistanın yapımcısına bildirin.",
    signed_out: "Hesabınızın OctopusOn SEO oturumu kapanmış. Yeniden oturum açıp tekrar deneyin.",
    workspace_pick: "Hangi çalışma alanını kullansın?",
    own_workspace: "Kendi çalışma alanım",
};

const EN: Texts = Texts {
    lang: "en",
    title: "Connect an assistant",
    heading: "{name} wants to use your GEO-SEO Platform account",
    verified: "Verified address: {host}",
    unverified: "This app calls itself “{name}”; we cannot check that name.",
    returns_web: "After you choose, you go back to {host}.",
    returns_local: "After you choose, you go back to a program on this computer ({where}).",
    local_warning: "Allow it only if you started this connection on this computer yourself just now.",
    account: "Account: {email}",
    can: "If you allow it, it can:",
    can_read: "read your projects and their data with the platform's tools;",
    can_change: "add keywords, start checks and change the settings the tools allow;",
    can_spend: "buy paid data only after you approve the price in the conversation (paid from your OctopusOn SEO credits or your own keys).",
    later: "You can disconnect it at any time under Settings → AI assistants.",
    allow: "Allow",
    deny: "Cancel",
    failed: "This connection cannot go on",
    unknown: "We do not know this assistant. Remove the connection in the assistant and add it again.",
    bad_redirect: "The assistant asked to go back to an address it did not register.",
    expired: "This page expired or was used already. Start connecting again in the assistant.",
    document: "The assistant's description could not be read: {reason}",
    invalid: "The assistant's request is not valid ({reason}). Tell the assistant's makers.",
    signed_out: "Your account is no longer signed in to OctopusOn SEO. Sign in again and retry.",
    workspace_pick: "Which workspace should it use?",
    own_workspace: "My own workspace",
};

const DE: Texts = Texts {
    lang: "de",
    title: "Assistenten verbinden",
    heading: "{name} möchte Ihr GEO-SEO-Platform-Konto nutzen",
    verified: "Geprüfte Adresse: {host}",
    unverified: "Diese App nennt sich „{name}“; den Namen können wir nicht prüfen.",
    returns_web: "Nach Ihrer Wahl kehren Sie zu {host} zurück.",
    returns_local: "Nach Ihrer Wahl kehren Sie zu einem Programm auf diesem Computer zurück ({where}).",
    local_warning: "Erlauben Sie es nur, wenn Sie diese Verbindung gerade selbst auf diesem Computer gestartet haben.",
    account: "Konto: {email}",
    can: "Wenn Sie es erlauben, kann er:",
    can_read: "Ihre Projekte und deren Daten mit den Werkzeugen der Plattform lesen;",
    can_change: "Keywords hinzufügen, Prüfungen starten und die Einstellungen ändern, die die Werkzeuge erlauben;",
    can_spend: "kostenpflichtige Daten erst kaufen, nachdem Sie den Preis im Gespräch bestätigt haben (bezahlt mit Ihren OctopusOn-SEO-Credits oder Ihren eigenen Schlüsseln).",
    later: "Sie können die Verbindung jederzeit unter Einstellungen → KI-Assistenten trennen.",
    allow: "Erlauben",
    deny: "Abbrechen",
    failed: "Diese Verbindung kann nicht fortgesetzt werden",
    unknown: "Wir kennen diesen Assistenten nicht. Entfernen Sie die Verbindung im Assistenten und fügen Sie sie neu hinzu.",
    bad_redirect: "Der Assistent wollte zu einer Adresse zurück, die er nicht registriert hat.",
    expired: "Diese Seite ist abgelaufen oder wurde schon benutzt. Starten Sie die Verbindung im Assistenten neu.",
    document: "Die Beschreibung des Assistenten konnte nicht gelesen werden: {reason}",
    invalid: "Die Anfrage des Assistenten ist ungültig ({reason}). Melden Sie es den Entwicklern des Assistenten.",
    signed_out: "Ihr Konto ist nicht mehr bei OctopusOn SEO angemeldet. Melden Sie sich erneut an und versuchen Sie es noch einmal.",
    workspace_pick: "Welchen Arbeitsbereich soll er nutzen?",
    own_workspace: "Mein eigener Arbeitsbereich",
};

const ES: Texts = Texts {
    lang: "es",
    title: "Conectar un asistente",
    heading: "{name} quiere usar su cuenta de GEO-SEO Platform",
    verified: "Dirección verificada: {host}",
    unverified: "Esta aplicación se llama a sí misma «{name}»; no podemos comprobar ese nombre.",
    returns_web: "Después de elegir, volverá a {host}.",
    returns_local: "Después de elegir, volverá a un programa de este ordenador ({where}).",
    local_warning: "Permítalo solo si acaba de iniciar usted mismo esta conexión en este ordenador.",
    account: "Cuenta: {email}",
    can: "Si lo permite, podrá:",
    can_read: "leer sus proyectos y sus datos con las herramientas de la plataforma;",
    can_change: "añadir palabras clave, iniciar comprobaciones y cambiar los ajustes que permiten las herramientas;",
    can_spend: "comprar datos de pago solo después de que usted apruebe el precio en la conversación (se pagan con sus créditos de OctopusOn SEO o con sus propias claves).",
    later: "Puede desconectarlo cuando quiera en Ajustes → Asistentes de IA.",
    allow: "Permitir",
    deny: "Cancelar",
    failed: "Esta conexión no puede continuar",
    unknown: "No conocemos este asistente. Elimine la conexión en el asistente y vuelva a añadirla.",
    bad_redirect: "El asistente pidió volver a una dirección que no registró.",
    expired: "Esta página caducó o ya se usó. Vuelva a iniciar la conexión en el asistente.",
    document: "No se pudo leer la descripción del asistente: {reason}",
    invalid: "La solicitud del asistente no es válida ({reason}). Avise a los creadores del asistente.",
    signed_out: "Su cuenta ya no tiene la sesión de OctopusOn SEO abierta. Vuelva a iniciar sesión e inténtelo de nuevo.",
    workspace_pick: "¿Qué espacio de trabajo debe usar?",
    own_workspace: "Mi propio espacio de trabajo",
};

impl Texts {
    /// The language code.
    pub const fn lang(&self) -> &'static str {
        self.lang
    }
}

/// The texts in the language the browser prefers most (English when none of ours).
pub fn texts_for(headers: &HeaderMap) -> &'static Texts {
    let accepted = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let mut choices: Vec<(f32, &str)> = accepted
        .split(',')
        .filter_map(|part| {
            let mut pieces = part.trim().split(';');
            let tag = pieces.next()?.trim();
            let weight = pieces
                .find_map(|piece| piece.trim().strip_prefix("q="))
                .and_then(|q| q.parse::<f32>().ok())
                .unwrap_or(1.0);
            Some((weight, tag))
        })
        .collect();
    choices.sort_by(|a, b| b.0.total_cmp(&a.0));
    choices
        .into_iter()
        .filter(|(weight, _)| *weight > 0.0)
        .find_map(|(_, tag)| {
            match tag
                .split('-')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str()
            {
                "tr" => Some(&TR),
                "en" => Some(&EN),
                "de" => Some(&DE),
                "es" => Some(&ES),
                _ => None,
            }
        })
        .unwrap_or(&EN)
}

/// `text` safe inside HTML text and quoted attributes.
pub fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(c),
        }
    }
    escaped
}

/// A text with its placeholders filled, escaped.
pub fn fill(text: &str, pairs: &[(&str, &str)]) -> String {
    let mut filled = escape(text);
    for (key, value) in pairs {
        filled = filled.replace(
            &format!("{{{key}}}"),
            &format!("<strong>{}</strong>", escape(value)),
        );
    }
    filled
}

const MARK: &str = r##"<svg class="mark" viewBox="0 0 64 64" aria-hidden="true"><defs><linearGradient id="f" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#fff"/><stop offset=".55" stop-color="#eef1f6"/><stop offset="1" stop-color="#c3cad8"/></linearGradient><linearGradient id="s" x1="0" y1="1" x2="1" y2="0"><stop offset=".3" stop-color="#fff" stop-opacity="0"/><stop offset=".5" stop-color="#fff" stop-opacity=".55"/><stop offset=".7" stop-color="#fff" stop-opacity="0"/></linearGradient></defs><path fill="url(#f)" d="M31.95 3.93 L46.21 12.70 L46.21 28.72 L60.73 37.39 L49.34 43.59 L34.02 34.57 L34.07 18.85 L20.96 10.63 Z"/><path fill="url(#s)" d="M31.95 3.93 L46.21 12.70 L46.21 28.72 L60.73 37.39 L49.34 43.59 L34.02 34.57 L34.07 18.85 L20.96 10.63 Z"/><path fill="url(#f)" d="M17.69 12.39 L29.83 19.80 L29.83 34.67 L13.65 44.25 L13.71 59.01 L1.81 51.66 L1.86 38.05 L17.69 28.47 Z"/><path fill="url(#s)" d="M17.69 12.39 L29.83 19.80 L29.83 34.67 L13.65 44.25 L13.71 59.01 L1.81 51.66 L1.86 38.05 L17.69 28.47 Z"/><path fill="url(#f)" d="M31.95 38.10 L48.48 47.98 L62.19 40.27 L62.19 51.66 L48.08 60.07 L31.90 50.80 L16.28 59.62 L16.33 47.27 Z"/><path fill="url(#s)" d="M31.95 38.10 L48.48 47.98 L62.19 40.27 L62.19 51.66 L48.08 60.07 L31.90 50.80 L16.28 59.62 L16.33 47.27 Z"/></svg>"##;

const STYLE: &str = "*{box-sizing:border-box}body{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:24px 16px;font:16px/1.5 -apple-system,BlinkMacSystemFont,'Segoe UI',system-ui,sans-serif;color:#fff;background:#0b1a3a linear-gradient(135deg,#24357a,#182559 50%,#0b1a3a)}main{width:100%;max-width:520px;padding:32px;border-radius:22px;background:rgba(255,255,255,.08);border:1px solid rgba(255,255,255,.16);box-shadow:0 24px 60px rgba(0,0,0,.35);backdrop-filter:blur(24px)}.brand{display:flex;align-items:center;gap:10px;margin-bottom:24px;font-weight:600;color:#cfe0ff}.mark{width:32px;height:32px}h1{margin:0 0 16px;font-size:24px;line-height:1.25}p{margin:0 0 12px;color:#dbe4ff}ul{margin:0 0 16px;padding-left:20px;color:#dbe4ff}li{margin:4px 0}.who{padding:12px 14px;border-radius:14px;background:rgba(255,255,255,.06);margin-bottom:16px}.who p:last-child{margin:0}.warn{padding:10px 14px;border-radius:14px;background:rgba(255,196,87,.14);color:#ffe2a8}.ok{color:#7fe7f2}.small{font-size:14px;color:#b7c4e6}.actions{display:flex;gap:12px;margin-top:24px;flex-wrap:wrap}button{flex:1 1 140px;padding:12px 18px;border-radius:12px;border:1px solid rgba(255,255,255,.3);font:inherit;font-weight:600;cursor:pointer;background:transparent;color:#fff}button.primary{background:#fff;color:#0b1a3a;border-color:#fff}button:focus-visible{outline:3px solid #7fe7f2;outline-offset:2px}strong{color:#fff;overflow-wrap:anywhere}a.link{color:#7fe7f2;font-weight:600}.choices{border:0;margin:0 0 16px;padding:0}.choices legend{padding:0;margin-bottom:8px;color:#dbe4ff}.choices label{display:flex;align-items:center;gap:10px;padding:10px 12px;margin-bottom:8px;border-radius:12px;border:1px solid rgba(255,255,255,.2);cursor:pointer}.choices input{accent-color:#7fe7f2;width:18px;height:18px}";

fn document(texts: &Texts, title: &str, body: &str) -> String {
    document_of(texts.lang, title, body)
}

/// A whole page in the sign-in pages' frame and style (the invitation page uses it too).
pub fn document_of(lang: &str, title: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta name=\"robots\" content=\"noindex\"><meta name=\"referrer\" content=\"no-referrer\"><title>{title} · OctopusOn GEO-SEO Platform</title><style>{STYLE}</style></head><body><main><div class=\"brand\">{MARK}<span>OctopusOn GEO-SEO Platform</span></div>{body}</main></body></html>",
        title = escape(title),
    )
}

fn html(status: StatusCode, text: String) -> Response {
    (
        status,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        text,
    )
        .into_response()
}

/// What the consent page shows.
pub struct Consent<'a> {
    /// The assistant's name.
    pub name: &'a str,
    /// Its verified address, for one described at its own address.
    pub verified_host: Option<&'a str>,
    /// Where it returns: a web host, or `None` with `local` for a program on this computer.
    pub returns_to: Option<&'a str>,
    /// What the local program is (`localhost`, `cursor://`).
    pub local: &'a str,
    /// The account's e-mail.
    pub email: Option<&'a str>,
    /// The waiting request.
    pub request: &'a str,
    /// The session's CSRF token.
    pub csrf: &'a str,
    /// The workspaces the assistant may work in, as (id, label); a choice only with two or
    /// more.
    pub workspaces: &'a [(String, String)],
}

/// The consent page.
pub fn consent(texts: &Texts, consent: &Consent<'_>) -> Response {
    let name = consent.name;
    let who = match consent.verified_host {
        Some(host) => format!(
            "<p class=\"ok\">✓ {}</p>",
            fill(texts.verified, &[("host", host)])
        ),
        None => format!("<p>{}</p>", fill(texts.unverified, &[("name", name)])),
    };
    let returns = match consent.returns_to {
        Some(host) => fill(texts.returns_web, &[("host", host)]),
        None => fill(texts.returns_local, &[("where", consent.local)]),
    };
    let account = consent.email.map_or_else(String::new, |email| {
        format!(
            "<p class=\"small\">{}</p>",
            fill(texts.account, &[("email", email)])
        )
    });
    let warning = if consent.returns_to.is_none() || consent.verified_host.is_none() {
        format!("<p class=\"warn\">{}</p>", escape(texts.local_warning))
    } else {
        String::new()
    };
    let mut body = format!(
        "<h1>{}</h1><div class=\"who\">{who}<p>{returns}</p>{account}</div>{warning}",
        fill(texts.heading, &[("name", name)])
    );
    let _ = write!(
        body,
        "<p>{}</p><ul><li>{}</li><li>{}</li><li>{}</li></ul><p class=\"small\">{}</p>",
        escape(texts.can),
        escape(texts.can_read),
        escape(texts.can_change),
        escape(texts.can_spend),
        escape(texts.later)
    );
    let choices = if consent.workspaces.len() > 1 {
        let mut options = String::new();
        for (n, (id, label)) in consent.workspaces.iter().enumerate() {
            let _ = write!(
                options,
                "<label><input type=\"radio\" name=\"workspace\" value=\"{}\"{}> {}</label>",
                escape(id),
                if n == 0 { " checked" } else { "" },
                escape(label)
            );
        }
        format!(
            "<fieldset class=\"choices\"><legend>{}</legend>{options}</fieldset>",
            escape(texts.workspace_pick)
        )
    } else {
        String::new()
    };
    let _ = write!(
        body,
        "<form method=\"post\" action=\"/oauth/authorize\"><input type=\"hidden\" name=\"request\" value=\"{}\"><input type=\"hidden\" name=\"csrf\" value=\"{}\">{choices}<div class=\"actions\"><button type=\"submit\" name=\"decision\" value=\"deny\">{}</button><button class=\"primary\" type=\"submit\" name=\"decision\" value=\"allow\">{}</button></div></form>",
        escape(consent.request),
        escape(consent.csrf),
        escape(texts.deny),
        escape(texts.allow)
    );
    html(StatusCode::OK, document(texts, texts.title, &body))
}

/// A page saying why the connection cannot go on (nothing is sent back to the assistant).
pub fn failed(texts: &Texts, status: StatusCode, message: &str, reason: &str) -> Response {
    let body = format!(
        "<h1>{}</h1><p>{}</p>",
        escape(texts.failed),
        fill(message, &[("reason", reason)])
    );
    html(status, document(texts, texts.failed, &body))
}
