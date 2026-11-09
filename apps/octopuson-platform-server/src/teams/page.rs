//! The page an invitation link opens, the invitation e-mail, and role names, in Turkish,
//! English, German and Spanish. The page has no script, like the assistants' consent page,
//! whose frame and style it shares.

use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::permissions::Role;
use crate::oauth::page::{document_of, escape, fill};

/// The texts of one language.
pub struct Texts {
    /// Language code.
    pub lang: &'static str,
    title: &'static str,
    heading: &'static str,
    role_line: &'static str,
    admin: &'static str,
    editor: &'static str,
    viewer: &'static str,
    client: &'static str,
    pays: &'static str,
    account: &'static str,
    accept: &'static str,
    decline: &'static str,
    failed: &'static str,
    /// The invitation is for another address.
    pub wrong_email: &'static str,
    /// The link is not valid, expired or used.
    pub gone: &'static str,
    /// The invitation was declined.
    pub declined: &'static str,
    /// The workspace has no room.
    pub full: &'static str,
    /// The page waited too long or was answered elsewhere.
    pub expired: &'static str,
    open: &'static str,
    roles: [&'static str; 5],
    /// A workspace the owner did not name.
    pub unnamed: &'static str,
    mail_subject: &'static str,
    mail_text: &'static str,
}

const TR: Texts = Texts {
    lang: "tr",
    title: "Ekip daveti",
    heading: "{inviter} sizi “{team}” çalışma alanına davet ediyor",
    role_line: "Rolünüz: {role}",
    admin: "Kaynaklar, anahtarlar, bütçeler ve üyeler dahil her şeyi yönetebilirsiniz.",
    editor: "Projelerde çalışır, aylık bütçeler içinde ücretli veri alabilirsiniz.",
    viewer: "Bütün projeleri ve raporları görebilirsiniz; bir şey değiştiremez ve harcayamazsınız.",
    client: "Size açılan projelerin sonuçlarını ve raporlarını görebilirsiniz: {projects}.",
    pays: "Ücretli veriyi çalışma alanının sahibi öder (kredisi ya da anahtarları).",
    account: "Hesap: {email}",
    accept: "Daveti kabul et",
    decline: "Reddet",
    failed: "Bu davet açılamıyor",
    wrong_email: "Bu davet {invited} adresi için. Şu anda {email} ile oturum açtınız. O adresin OctopusOn SEO hesabıyla oturum açıp bağlantıyı yeniden açın.",
    gone: "Bu davet geçerli değil, süresi dolmuş ya da kullanılmış. Sizi davet eden kişiden yeni bir bağlantı isteyin.",
    declined: "Daveti reddettiniz.",
    full: "Bu çalışma alanında yer kalmadı (en çok 20 üye). Sizi davet eden kişiye haber verin.",
    expired: "Bu sayfanın süresi doldu. Davet bağlantısını yeniden açın.",
    open: "GEO-SEO Platform'u aç",
    roles: ["Sahip", "Yönetici", "Editör", "İzleyici", "Müşteri"],
    unnamed: "{email} çalışma alanı",
    mail_subject: "{inviter} sizi OctopusOn GEO-SEO Platform'daki “{team}” çalışma alanına davet ediyor",
    mail_text: "Merhaba,\n\n{inviter}, sizi OctopusOn GEO-SEO Platform'daki “{team}” çalışma alanına {role} olarak davet ediyor.\n\nDaveti kabul etmek için bağlantıyı açın ve {email} adresli OctopusOn SEO hesabınızla oturum açın:\n{link}\n\nBağlantı 7 gün geçerlidir. Bu daveti beklemiyorsanız bu e-postayı yok sayabilirsiniz.\n",
};

const EN: Texts = Texts {
    lang: "en",
    title: "Team invitation",
    heading: "{inviter} invites you to the “{team}” workspace",
    role_line: "Your role: {role}",
    admin: "You can manage everything, including sources, keys, budgets and members.",
    editor: "You work on projects and can buy paid data within the monthly budgets.",
    viewer: "You can see every project and report; you cannot change or spend anything.",
    client: "You can see the results and reports of the projects opened to you: {projects}.",
    pays: "Paid data is paid by the workspace owner (their credits or keys).",
    account: "Account: {email}",
    accept: "Accept invitation",
    decline: "Decline",
    failed: "This invitation cannot be opened",
    wrong_email: "This invitation is for {invited}. You are signed in as {email}. Sign in with that address's OctopusOn SEO account and open the link again.",
    gone: "This invitation is not valid, has expired or was used. Ask whoever invited you for a new link.",
    declined: "You declined the invitation.",
    full: "This workspace has no room left (at most 20 members). Tell whoever invited you.",
    expired: "This page expired. Open the invitation link again.",
    open: "Open GEO-SEO Platform",
    roles: ["Owner", "Admin", "Editor", "Viewer", "Client"],
    unnamed: "{email}'s workspace",
    mail_subject: "{inviter} invites you to the “{team}” workspace on OctopusOn GEO-SEO Platform",
    mail_text: "Hello,\n\n{inviter} invites you to the “{team}” workspace on OctopusOn GEO-SEO Platform as {role}.\n\nTo accept, open the link and sign in with your OctopusOn SEO account for {email}:\n{link}\n\nThe link works for 7 days. If you did not expect this invitation, you can ignore this e-mail.\n",
};

const DE: Texts = Texts {
    lang: "de",
    title: "Team-Einladung",
    heading: "{inviter} lädt Sie in den Arbeitsbereich „{team}“ ein",
    role_line: "Ihre Rolle: {role}",
    admin: "Sie können alles verwalten, auch Quellen, Schlüssel, Budgets und Mitglieder.",
    editor: "Sie arbeiten an Projekten und können innerhalb der Monatsbudgets kostenpflichtige Daten kaufen.",
    viewer: "Sie sehen alle Projekte und Berichte; Sie können nichts ändern oder ausgeben.",
    client: "Sie sehen die Ergebnisse und Berichte der für Sie freigegebenen Projekte: {projects}.",
    pays: "Kostenpflichtige Daten bezahlt der Inhaber des Arbeitsbereichs (seine Credits oder Schlüssel).",
    account: "Konto: {email}",
    accept: "Einladung annehmen",
    decline: "Ablehnen",
    failed: "Diese Einladung lässt sich nicht öffnen",
    wrong_email: "Diese Einladung gilt für {invited}. Sie sind als {email} angemeldet. Melden Sie sich mit dem OctopusOn-SEO-Konto dieser Adresse an und öffnen Sie den Link erneut.",
    gone: "Diese Einladung ist ungültig, abgelaufen oder wurde schon benutzt. Bitten Sie die einladende Person um einen neuen Link.",
    declined: "Sie haben die Einladung abgelehnt.",
    full: "In diesem Arbeitsbereich ist kein Platz mehr (höchstens 20 Mitglieder). Sagen Sie der einladenden Person Bescheid.",
    expired: "Diese Seite ist abgelaufen. Öffnen Sie den Einladungslink erneut.",
    open: "GEO-SEO Platform öffnen",
    roles: [
        "Inhaber",
        "Administrator",
        "Bearbeiter",
        "Betrachter",
        "Kunde",
    ],
    unnamed: "Arbeitsbereich von {email}",
    mail_subject: "{inviter} lädt Sie in den Arbeitsbereich „{team}“ auf OctopusOn GEO-SEO Platform ein",
    mail_text: "Hallo,\n\n{inviter} lädt Sie als {role} in den Arbeitsbereich „{team}“ auf OctopusOn GEO-SEO Platform ein.\n\nZum Annehmen öffnen Sie den Link und melden sich mit Ihrem OctopusOn-SEO-Konto für {email} an:\n{link}\n\nDer Link gilt 7 Tage. Wenn Sie diese Einladung nicht erwartet haben, können Sie diese E-Mail ignorieren.\n",
};

const ES: Texts = Texts {
    lang: "es",
    title: "Invitación al equipo",
    heading: "{inviter} le invita al espacio de trabajo «{team}»",
    role_line: "Su rol: {role}",
    admin: "Puede gestionar todo, incluidos fuentes, claves, presupuestos y miembros.",
    editor: "Trabaja en los proyectos y puede comprar datos de pago dentro de los presupuestos mensuales.",
    viewer: "Puede ver todos los proyectos e informes; no puede cambiar ni gastar nada.",
    client: "Puede ver los resultados y los informes de los proyectos abiertos para usted: {projects}.",
    pays: "Los datos de pago los paga el propietario del espacio de trabajo (sus créditos o claves).",
    account: "Cuenta: {email}",
    accept: "Aceptar invitación",
    decline: "Rechazar",
    failed: "No se puede abrir esta invitación",
    wrong_email: "Esta invitación es para {invited}. Ha iniciado sesión como {email}. Inicie sesión con la cuenta de OctopusOn SEO de esa dirección y vuelva a abrir el enlace.",
    gone: "Esta invitación no es válida, caducó o ya se usó. Pida un nuevo enlace a quien le invitó.",
    declined: "Ha rechazado la invitación.",
    full: "Este espacio de trabajo ya no tiene sitio (como máximo 20 miembros). Avise a quien le invitó.",
    expired: "Esta página caducó. Vuelva a abrir el enlace de la invitación.",
    open: "Abrir GEO-SEO Platform",
    roles: [
        "Propietario",
        "Administrador",
        "Editor",
        "Lector",
        "Cliente",
    ],
    unnamed: "Espacio de trabajo de {email}",
    mail_subject: "{inviter} le invita al espacio de trabajo «{team}» en OctopusOn GEO-SEO Platform",
    mail_text: "Hola:\n\n{inviter} le invita al espacio de trabajo «{team}» en OctopusOn GEO-SEO Platform como {role}.\n\nPara aceptar, abra el enlace e inicie sesión con su cuenta de OctopusOn SEO de {email}:\n{link}\n\nEl enlace funciona durante 7 días. Si no esperaba esta invitación, puede ignorar este correo.\n",
};

/// The texts of a language code (English for any other).
pub fn texts_of(lang: &str) -> &'static Texts {
    match lang {
        "tr" => &TR,
        "de" => &DE,
        "es" => &ES,
        _ => &EN,
    }
}

/// The texts in the language the browser prefers.
pub fn texts_for(headers: &HeaderMap) -> &'static Texts {
    texts_of(crate::oauth::page::texts_for(headers).lang())
}

impl Texts {
    /// A role's name.
    pub fn role(&self, role: Role) -> &'static str {
        match role {
            Role::Owner => self.roles[0],
            Role::Admin => self.roles[1],
            Role::Editor => self.roles[2],
            Role::Viewer => self.roles[3],
            Role::Client => self.roles[4],
        }
    }

    /// A workspace's name, or the owner's address when it has none.
    pub fn team(&self, name: Option<&str>, owner_email: Option<&str>) -> String {
        name.map_or_else(
            || self.unnamed.replace("{email}", owner_email.unwrap_or("?")),
            str::to_owned,
        )
    }

    /// The invitation e-mail: its subject and text.
    pub fn mail(&self, invite: &Invite<'_>, link: &str) -> (String, String) {
        let pairs = |text: &str| {
            text.replace("{inviter}", invite.inviter)
                .replace("{team}", invite.team)
                .replace("{role}", self.role(invite.role))
                .replace("{email}", invite.email)
                .replace("{link}", link)
        };
        (pairs(self.mail_subject), pairs(self.mail_text))
    }
}

/// What an invitation offers, as the page and the e-mail say it.
pub struct Invite<'a> {
    /// Who sends it.
    pub inviter: &'a str,
    /// The workspace's name.
    pub team: &'a str,
    /// The role it gives.
    pub role: Role,
    /// The address it is for.
    pub email: &'a str,
    /// The projects it opens to a client (their names).
    pub projects: &'a [String],
}

/// An address shown as `a•••@example.com`.
pub fn masked(email: &str) -> String {
    match email.split_once('@') {
        Some((name, domain)) => {
            let first: String = name.chars().take(1).collect();
            format!("{first}•••@{domain}")
        }
        None => "•••".to_owned(),
    }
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

/// The invitation page with its two answers.
pub fn invitation(
    texts: &Texts,
    invite: &Invite<'_>,
    signed_in_as: &str,
    link: &str,
    csrf: &str,
) -> Response {
    let role = invite.role;
    let about = match role {
        Role::Owner | Role::Admin => escape(texts.admin),
        Role::Editor => escape(texts.editor),
        Role::Viewer => escape(texts.viewer),
        Role::Client => fill(texts.client, &[("projects", &invite.projects.join(", "))]),
    };
    let pays = if matches!(role, Role::Admin | Role::Editor) {
        format!("<p class=\"small\">{}</p>", escape(texts.pays))
    } else {
        String::new()
    };
    let body = format!(
        "<h1>{}</h1><div class=\"who\"><p>{}</p><p>{about}</p><p class=\"small\">{}</p></div>{pays}<form method=\"post\" action=\"/invite/{}\"><input type=\"hidden\" name=\"csrf\" value=\"{}\"><div class=\"actions\"><button type=\"submit\" name=\"decision\" value=\"decline\">{}</button><button class=\"primary\" type=\"submit\" name=\"decision\" value=\"accept\">{}</button></div></form>",
        fill(
            texts.heading,
            &[("inviter", invite.inviter), ("team", invite.team)]
        ),
        fill(texts.role_line, &[("role", texts.role(role))]),
        fill(texts.account, &[("email", signed_in_as)]),
        escape(link),
        escape(csrf),
        escape(texts.decline),
        escape(texts.accept),
    );
    html(StatusCode::OK, document_of(texts.lang, texts.title, &body))
}

/// A page saying why the invitation cannot be taken, with the way into the program.
pub fn failed(
    texts: &Texts,
    status: StatusCode,
    message: &str,
    pairs: &[(&str, &str)],
) -> Response {
    let body = format!(
        "<h1>{}</h1><p>{}</p><p><a class=\"link\" href=\"/\">{}</a></p>",
        escape(texts.failed),
        fill(message, pairs),
        escape(texts.open)
    );
    html(status, document_of(texts.lang, texts.failed, &body))
}

/// A page after declining.
pub fn declined(texts: &Texts) -> Response {
    let body = format!(
        "<h1>{}</h1><p><a class=\"link\" href=\"/\">{}</a></p>",
        escape(texts.declined),
        escape(texts.open)
    );
    html(StatusCode::OK, document_of(texts.lang, texts.title, &body))
}
