// The messages of the wiki, by email: what gathered for who follows something, the address of a
// new person, and an address for who forgot the password. The installation names the server
// that sends them, and without one the wiki sends nothing.
import { createTransport } from "nodemailer";

import type { Db } from "./db.ts";
import { type Notice, Notices } from "./notices.ts";
import type { Principal, Principals } from "./principals.ts";

export interface Message {
  to: string;
  subject: string;
  text: string;
}

export type Send = (message: Message) => Promise<void>;

/** Send through the server of an address such as `smtps://user:password@mail.example.com`. */
export function smtp(url: string, from: string): Send {
  const transport = createTransport(url);
  return async ({ to, subject, text }) => {
    await transport.sendMail({ from, to, subject, text });
  };
}

type Language = "en" | "pt";

/** The sentences of a message, in the two languages of the screens. `{name}` is filled in. */
const WORDS: Readonly<Record<string, Readonly<Record<Language, string>>>> = {
  change: { en: "{by} changed {title}", pt: "{by} mudou {title}" },
  review: { en: "{by} proposes a change to {title}", pt: "{by} propõe uma mudança em {title}" },
  reviewNew: { en: "{by} proposes a change", pt: "{by} propõe uma mudança" },
  approved: { en: "{by} published your proposal", pt: "{by} publicou a sua proposta" },
  rejected: { en: "{by} refused your proposal", pt: "{by} recusou a sua proposta" },
  comment: { en: "{by} commented on {title}", pt: "{by} comentou em {title}" },
  reply: { en: "{by} answered your comment on {title}", pt: "{by} respondeu ao seu comentário em {title}" },
  mention: { en: "{by} mentioned you in a comment on {title}", pt: "{by} mencionou você em um comentário em {title}" },
  more1: { en: " and 1 other document", pt: " e mais 1 documento" },
  more: { en: " and {count} other documents", pt: " e mais {count} documentos" },
  many: { en: "{count} notices from the wiki", pt: "{count} avisos da wiki" },
  why: {
    en: "You get this message because you follow these documents in the wiki at {address}. To stop these messages, open {address}/notices.",
    pt: "Você recebe esta mensagem porque segue estes documentos na wiki em {address}. Para não receber mais, abra {address}/notices.",
  },
  inviteSubject: { en: "{by} gave you access to the wiki", pt: "{by} deu a você acesso à wiki" },
  invite: {
    en: "{name}, this address signs you in to the wiki at {address}. It is yours alone: whoever has it enters as you. After you sign in, choose a password in \"Your account\".\n\n{link}",
    pt: "{name}, este endereço abre a wiki em {address} para você. Ele é só seu: quem o tiver entra como você. Depois de entrar, escolha uma senha em \"Sua conta\".\n\n{link}",
  },
  forgotSubject: { en: "An address to sign in to the wiki", pt: "Um endereço para entrar na wiki" },
  forgot: {
    en: "{name}, someone asked for a way to sign in to the wiki at {address} with your email. This address signs you in once, within half an hour, and then you choose a new password. If it was not you, do nothing: your password still works.\n\n{link}",
    pt: "{name}, alguém pediu um jeito de entrar na wiki em {address} com o seu e-mail. Este endereço abre a wiki uma vez, dentro de meia hora, e depois você escolhe uma senha nova. Se não foi você, não faça nada: a sua senha continua valendo.\n\n{link}",
  },
};

function say(key: string, language: Language, values: Record<string, string | number> = {}): string {
  return (WORDS[key]?.[language] ?? key).replace(/\{(\w+)\}/g, (_, name: string) => String(values[name] ?? ""));
}

const pageUrl = (address: string, path: string): string => `${address}/w/${path.split("/").map(encodeURIComponent).join("/")}`;

export class Mail {
  /** Why the last message was not sent, or the empty text. The upkeep shows it. */
  problem = "";
  private readonly db: Db;
  private readonly principals: Principals;
  private readonly notices: Notices;
  private readonly send: Send;
  private readonly address: string;
  private readonly wait: number;
  private working = false;
  private asked = false;

  /** `wait` is how long a notice waits for others, in milliseconds, so that ten saves are one message. */
  constructor(db: Db, principals: Principals, options: { send: Send; address: string; wait?: number }) {
    this.db = db;
    this.principals = principals;
    this.notices = new Notices(db);
    this.send = options.send;
    this.address = options.address;
    this.wait = options.wait ?? 5 * 60_000;
  }

  /** Send to each person what gathered and was not read. The number of messages sent. */
  async sync(): Promise<number> {
    // Something happened while the messages were going out: look again when they are gone.
    if (this.working) {
      this.asked = true;
      return 0;
    }
    this.working = true;
    let sent = 0;
    try {
      const people = await this.db.query<Principal & { email: string; language: Language }>(
        `select p.id, p.name, p.kind, p.role, p.publish_under, '{}'::text[] as protected, p.email, p.language from principals p
         where p.kind = 'person' and p.revoked_at is null and p.mail = 'each' and p.email is not null
         and (select min(n.created_at) from notices n where n.principal_id = p.id and n.read_at is null and n.mailed_at is null) <= now() - $1 * interval '1 millisecond'`,
        [this.wait],
      );
      for (const person of people) {
        // What is told after this moment waits for the next message, even if it arrives while this one leaves.
        const [{ last } = { last: 0 }] = await this.db.query<{ last: number }>("select coalesce(max(id), 0) as last from notices where principal_id = $1", [person.id]);
        const notices = (await this.notices.of(person, await this.principals.hidden(person), "to mail")).filter((one) => one.id <= last);
        if (notices.length) await this.send({ to: person.email, ...this.digest(notices.reverse(), person.language) });
        // What the person no longer reads is marked too, or it would be looked at for ever.
        await this.db.query("update notices set mailed_at = now() where principal_id = $1 and read_at is null and mailed_at is null and id <= $2", [person.id, last]);
        if (notices.length) sent++;
      }
      this.problem = "";
    } catch (error) {
      this.problem = `The email was not sent: ${error instanceof Error ? error.message : String(error)}`;
    } finally {
      this.working = false;
    }
    if (this.asked) {
      this.asked = false;
      sent += await this.sync();
    }
    return sent;
  }

  /** The address of a new person, or a new one for someone who lost theirs. */
  async invite(id: number, token: string, by: Principal): Promise<void> {
    const person = await this.principals.reachable(id);
    if (!person) return;
    await this.send({
      to: person.email,
      subject: say("inviteSubject", person.language, { by: by.name }),
      text: say("invite", person.language, { name: person.name, address: this.address, link: `${this.address}/sign-in#${token}` }),
    });
  }

  /** The answer is the same whether the email is of someone or not, so nobody learns who has access. */
  async forgot(email: string): Promise<void> {
    const reset = await this.principals.reset(email);
    if (!reset) return;
    try {
      await this.send({
        to: reset.email,
        subject: say("forgotSubject", reset.language),
        text: say("forgot", reset.language, { name: reset.name, address: this.address, link: `${this.address}/sign-in#${reset.token}` }),
      });
    } catch (error) {
      this.problem = `The email was not sent: ${error instanceof Error ? error.message : String(error)}`;
    }
  }

  private digest(notices: readonly Notice[], language: Language): { subject: string; text: string } {
    const lines = notices.map((notice) => {
      const more = notice.more === 0 ? "" : notice.more === 1 ? say("more1", language) : say("more", language, { count: notice.more });
      const title = `${notice.title ?? ""}${more}`;
      const head = say(notice.kind === "review" && !notice.title ? "reviewNew" : notice.kind, language, { by: notice.by, title });
      const said = notice.text ?? (notice.kind === "rejected" && notice.note ? `${notice.message}. ${notice.note}` : notice.message);
      const link = notice.kind === "review" || !notice.path ? `${this.address}/changes/${notice.change_id}` : pageUrl(this.address, notice.path);
      return { head, text: `${head}${said ? `: ${said}` : ""}\n${link}` };
    });
    const subject = lines.length === 1 ? (lines[0]?.head ?? "") : say("many", language, { count: lines.length });
    return { subject, text: `${lines.map(({ text }) => text).join("\n\n")}\n\n${say("why", language, { address: this.address })}\n` };
  }
}
