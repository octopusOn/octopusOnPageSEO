// Settings → Team (web): the workspace's name, its members and their roles, invitations, and
// for a member the way out. The server checks every change; only the owner and admins see the
// management parts.

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Copy, LogOut, MailPlus, Trash2, UserRound, Users } from "lucide-react";
import { Button, Field } from "@octopusseo/ui";
import { api } from "../../api/client";
import type { MadeInvitation, Role, TeamInfo, TeamMember } from "../../api/types";
import { useI18n } from "../../i18n";
import { useShell } from "../../lib/context";
import { relativeTime } from "../../lib/format";
import { workspaceLabel } from "../../lib/workspace";
import { isoOf } from "./mcp";

const GIVEN_ROLES: Role[] = ["admin", "editor", "viewer", "client"];

/** The roles someone may give: only the owner makes admins. */
function rolesFor(giver: Role): Role[] {
  return GIVEN_ROLES.filter((role) => role !== "admin" || giver === "owner");
}

/** Check boxes of the projects a client sees. */
function ProjectPicker({ projects, chosen, onChange }: { projects: { id: number; name: string }[]; chosen: number[]; onChange: (ids: number[]) => void }) {
  const { t } = useI18n();
  return (
    <fieldset className="team-projects">
      <legend className="faint small">{t("teams.inviteProjects")}</legend>
      {projects.map((project) => (
        <label key={project.id} className="team-project">
          <input
            type="checkbox"
            checked={chosen.includes(project.id)}
            onChange={(event) => onChange(event.target.checked ? [...chosen, project.id] : chosen.filter((id) => id !== project.id))}
          />
          <span>{project.name}</span>
        </label>
      ))}
    </fieldset>
  );
}

function RoleSelect({ value, giver, onChange, id }: { value: Role; giver: Role; onChange: (role: Role) => void; id?: string }) {
  const { t } = useI18n();
  return (
    <select id={id} className="oc-input" value={value} onChange={(event) => onChange(event.target.value as Role)}>
      {rolesFor(giver).map((role) => (
        <option key={role} value={role}>
          {t(`teams.role_${role}`)}
        </option>
      ))}
    </select>
  );
}

/** One member: their role (and a client's projects), saved when changed, and removing them. */
function MemberRow({ member, team, onDone }: { member: TeamMember; team: TeamInfo; onDone: () => void }) {
  const { t, locale } = useI18n();
  const { notify, fail } = useShell();
  const [role, setRole] = useState<Role>(member.role);
  const [projects, setProjects] = useState<number[]>(member.projects);
  const touchable = member.role !== "admin" || team.role === "owner";
  const changed = role !== member.role || (role === "client" && projects.join() !== member.projects.join());
  const save = useMutation({
    mutationFn: () => api.setMemberRole(member.user_id, role, role === "client" ? projects : []),
    onSuccess: () => {
      notify(t("teams.roleSaved"));
      onDone();
    },
    onError: (thrown) => fail(thrown),
  });
  const remove = useMutation({
    mutationFn: () => api.removeMember(member.user_id),
    onSuccess: () => {
      notify(t("teams.removed"));
      onDone();
    },
    onError: (thrown) => fail(thrown),
  });
  const email = member.email ?? member.user_id;
  return (
    <li className="team-member">
      <UserRound size={15} aria-hidden="true" />
      <span className="token-name">
        <strong>{email}</strong>
        <small className="faint">{t("teams.joined", { time: relativeTime(isoOf(member.joined_at), locale) })}</small>
        {touchable && role === "client" && team.projects && <ProjectPicker projects={team.projects} chosen={projects} onChange={setProjects} />}
      </span>
      {touchable ? (
        <RoleSelect value={role} giver={team.role} onChange={setRole} />
      ) : (
        <span className="oc-badge">{t(`teams.role_${member.role}`)}</span>
      )}
      {touchable && changed && (
        <Button small primary busy={save.isPending} disabled={role === "client" && projects.length === 0} onClick={() => save.mutate()}>
          {t("teams.saveRole")}
        </Button>
      )}
      {touchable && (
        <Button
          small
          className="ghost"
          busy={remove.isPending}
          onClick={() => {
            if (window.confirm(t("teams.removeConfirm", { email }))) remove.mutate();
          }}
        >
          <Trash2 size={14} />
          {t("teams.remove")}
        </Button>
      )}
    </li>
  );
}

/** Inviting someone by e-mail; the link is shown to copy (and e-mailed when the server can). */
function Invite({ team, onDone }: { team: TeamInfo; onDone: () => void }) {
  const { t, lang } = useI18n();
  const { notify, fail } = useShell();
  const [email, setEmail] = useState("");
  const [role, setRole] = useState<Role>("editor");
  const [projects, setProjects] = useState<number[]>([]);
  const [made, setMade] = useState<MadeInvitation | null>(null);
  const invite = useMutation({
    mutationFn: () => api.inviteMember(email.trim(), role, role === "client" ? projects : [], lang),
    onSuccess: (answer) => {
      setMade(answer);
      setEmail("");
      setProjects([]);
      onDone();
    },
    onError: (thrown) => fail(thrown),
  });
  const full = (team.members?.length ?? 0) >= team.max_members;
  return (
    <>
      <h3 className="settings-subtitle">{t("teams.invite")}</h3>
      <form
        className="team-invite"
        onSubmit={(event) => {
          event.preventDefault();
          if (email.trim()) invite.mutate();
        }}
      >
        <Field label={t("teams.inviteEmail")}>
          <input className="oc-input" type="email" value={email} maxLength={254} autoComplete="off" onChange={(event) => setEmail(event.target.value)} placeholder="ad@ornek.com" />
        </Field>
        <Field label={t("teams.inviteRole")} hint={t(`teams.about_${role}`)}>
          <RoleSelect value={role} giver={team.role} onChange={setRole} />
        </Field>
        {role === "client" && team.projects && <ProjectPicker projects={team.projects} chosen={projects} onChange={setProjects} />}
        <Button type="submit" small primary busy={invite.isPending} disabled={!email.trim() || full || (role === "client" && projects.length === 0)}>
          <MailPlus size={14} />
          {t("teams.inviteButton")}
        </Button>
      </form>
      {full && <p className="faint small">{t("teams.limit", { count: team.max_members })}</p>}
      {made && (
        <div className="oc-banner success small team-made">
          <span>{made.mailed ? t("teams.inviteMailed", { email: made.invitation.email }) : t("teams.invited", { email: made.invitation.email })}</span>
          <div className="snippet">
            <div className="snippet-head">
              <span className="faint small">{t("teams.inviteLink")}</span>
              <Button
                small
                className="ghost"
                onClick={() =>
                  void navigator.clipboard
                    .writeText(made.link)
                    .then(() => notify(t("settings.copied")))
                    .catch(() => notify(t("settings.copyFailed"), true))
                }
              >
                <Copy size={14} />
                {t("settings.copy")}
              </Button>
            </div>
            <pre className="snippet-text">{made.link}</pre>
          </div>
        </div>
      )}
    </>
  );
}

/** The team's name, saved on its own. */
function TeamName({ team, onDone }: { team: TeamInfo; onDone: () => void }) {
  const { t } = useI18n();
  const { notify, fail } = useShell();
  const [name, setName] = useState(team.name ?? "");
  const save = useMutation({
    mutationFn: () => api.renameTeam(name),
    onSuccess: () => {
      notify(t("teams.nameSaved"));
      onDone();
    },
    onError: (thrown) => fail(thrown),
  });
  return (
    <form
      className="inline-form"
      onSubmit={(event) => {
        event.preventDefault();
        save.mutate();
      }}
    >
      <Field label={t("teams.name")} hint={t("teams.nameHint")}>
        <input className="oc-input" value={name} maxLength={60} onChange={(event) => setName(event.target.value)} placeholder={t("teams.namePlaceholder")} />
      </Field>
      <Button type="submit" small busy={save.isPending} disabled={name.trim() === (team.name ?? "")}>
        {t("common.save")}
      </Button>
    </form>
  );
}

export function TeamCard() {
  const { t, locale } = useI18n();
  const { notify, fail } = useShell();
  const queryClient = useQueryClient();
  const team = useQuery({ queryKey: ["team"], queryFn: api.team });
  const done = () => void queryClient.invalidateQueries({ queryKey: ["team"] });
  const revoke = useMutation({
    mutationFn: (id: string) => api.revokeInvitation(id),
    onSuccess: () => {
      notify(t("teams.revoked"));
      done();
    },
    onError: (thrown) => fail(thrown),
  });
  const leave = useMutation({
    mutationFn: () => api.leaveTeam(),
    onSuccess: () => {
      window.location.assign(`${window.location.pathname}#/dashboard`);
      window.location.reload();
    },
    onError: (thrown) => fail(thrown),
  });
  const data = team.data;
  if (!data) return null;
  const manages = data.role === "owner" || data.role === "admin";
  const label = workspaceLabel(data, t);
  return (
    <section className="oc-card team-card">
      <h2 className="oc-card-title">
        <Users size={17} aria-hidden="true" /> {t("teams.title")}
      </h2>
      {data.personal ? (
        <p className="faint">{t("teams.intro")}</p>
      ) : (
        <p className="faint">{t("teams.memberOf", { team: label, role: t(`teams.role_${data.role}`) })}</p>
      )}
      {manages && <TeamName key={data.name ?? ""} team={data} onDone={done} />}
      {manages && data.members && (
        <>
          <h3 className="settings-subtitle">{t("teams.members")}</h3>
          <ul className="token-list">
            <li className="team-member">
              <UserRound size={15} aria-hidden="true" />
              <span className="token-name">
                <strong>{data.owner_email ?? data.id}</strong>
                {data.personal && <small className="faint">{t("teams.you")}</small>}
              </span>
              <span className="oc-badge accent">{t("teams.role_owner")}</span>
            </li>
            {data.members.map((member) => (
              <MemberRow key={`${member.user_id}-${member.role}-${member.projects.join()}`} member={member} team={data} onDone={done} />
            ))}
          </ul>
          <Invite team={data} onDone={done} />
          <h3 className="settings-subtitle">{t("teams.invitations")}</h3>
          {(data.invitations ?? []).length === 0 ? (
            <p className="faint small">{t("teams.noInvitations")}</p>
          ) : (
            <ul className="token-list">
              {(data.invitations ?? []).map((invitation) => (
                <li key={invitation.id}>
                  <MailPlus size={15} aria-hidden="true" />
                  <span className="token-name">
                    <strong>{invitation.email}</strong>
                    <small className="faint">
                      {t(`teams.role_${invitation.role}`)} · {t("teams.expires", { time: relativeTime(isoOf(invitation.expires_at), locale) })}
                    </small>
                  </span>
                  <Button small className="ghost" busy={revoke.isPending && revoke.variables === invitation.id} onClick={() => revoke.mutate(invitation.id)}>
                    <Trash2 size={14} />
                    {t("teams.revoke")}
                  </Button>
                </li>
              ))}
            </ul>
          )}
          <p className="faint small">{t("teams.pays")}</p>
        </>
      )}
      {!data.personal && (
        <Button
          className="ghost"
          busy={leave.isPending}
          onClick={() => {
            if (window.confirm(t("teams.leaveConfirm", { team: label }))) leave.mutate();
          }}
        >
          <LogOut size={15} />
          {t("teams.leave")}
        </Button>
      )}
    </section>
  );
}
