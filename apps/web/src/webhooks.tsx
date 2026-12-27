// The addresses of other programs that the wiki tells when something happens. Only the owner
// names them, in Access.
import { type FormEvent, useState } from "react";

import { post, remove } from "./api.ts";
import { useAction, useApi, when } from "./hooks.ts";
import { Field, Form } from "./validation.tsx";
import { t } from "./words.ts";

interface Webhook {
  id: number;
  url: string;
  events: string[];
  last_at: string | null;
  last_status: number | null;
  last_error: string | null;
}

const EVENT_WORDS: Readonly<Record<string, string>> = {
  published: t("a change is published"),
  proposed: t("a change waits for a review"),
  rejected: t("a proposal is refused"),
  comment: t("someone comments"),
};

export function Webhooks() {
  const { data, error, reload } = useApi<{ webhooks: Webhook[]; events: string[] }>("/webhooks");
  const [url, setUrl] = useState("");
  const [events, setEvents] = useState<readonly string[]>(["published"]);
  const [secret, setSecret] = useState("");
  const { busy, error: failure, run } = useAction();
  const add = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      const made = await post<{ secret: string }>("/webhooks", { url, events });
      setSecret(made.secret);
      setUrl("");
      reload();
    });
  };
  const choose = (name: string, on: boolean) => setEvents(on ? [...events, name] : events.filter((one) => one !== name));
  return (
    <section aria-label={t("Webhooks")}>
      <h2>{t("Webhooks")}</h2>
      <p>{t("The wiki tells the address of another program when something happens: a chat that announces it, a site that is built again.")}</p>
      <p className="quiet">{t("A message says who changed which documents, with their addresses. It carries no content of a document and nothing of a closed folder.")}</p>
      {secret && (
        <div className="panel" role="status">
          <p>{t("Copy this secret now. The wiki cannot show it again.")}</p>
          <pre className="source">{secret}</pre>
          <p className="quiet">{t("The wiki signs each message with it. The other program checks the signature to know that the message came from this wiki.")}</p>
          <button onClick={() => setSecret("")}>{t("I copied it")}</button>
        </div>
      )}
      <Form className="panel stack" onSubmit={add}>
        <Field label={t("Address of the other program")} type="url" required maxLength={1000} value={url} onChange={(event) => setUrl(event.target.value)} placeholder="https://chat.example.com/hooks/wiki" spellCheck={false} />
        <fieldset>
          <legend>{t("Tell it when")}</legend>
          {(data?.events ?? Object.keys(EVENT_WORDS)).map((name) => (
            <label className="choice" key={name}><input type="checkbox" checked={events.includes(name)} onChange={(event) => choose(name, event.target.checked)} /> {EVENT_WORDS[name] ?? name}</label>
          ))}
        </fieldset>
        <div className="actions"><button className="primary" disabled={busy || !events.length}>{t("Add the address")}</button></div>
        {failure && <p className="problem" role="alert">{failure}</p>}
      </Form>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {data && data.webhooks.length > 0 && (
        <div className="scroll-x"><table className="list">
          <thead><tr><th>{t("Address")}</th><th>{t("Told when")}</th><th>{t("Last answer")}</th><th><span className="hidden">{t("Actions")}</span></th></tr></thead>
          <tbody>{data.webhooks.map((one) => (
            <tr key={one.id}>
              <td className="wrap">{one.url}</td>
              <td>{one.events.map((name) => EVENT_WORDS[name] ?? name).join(", ")}</td>
              <td>{!one.last_at ? <span className="quiet">{t("never called")}</span>
                : one.last_error ? <span className="problem">{one.last_error} <span className="quiet">{when(one.last_at)}</span></span>
                  : <>{t("It answered {status}", { status: one.last_status ?? 0 })} <span className="quiet">{when(one.last_at)}</span></>}</td>
              <td><div className="actions">
                <button disabled={busy} title={t("Sends a message of test to the address now")} onClick={() => void run(async () => { await post(`/webhooks/${one.id}/test`); reload(); })}>{t("Test")}</button>
                <button disabled={busy} onClick={() => void run(async () => { await remove(`/webhooks/${one.id}`); reload(); })}>{t("Remove")}</button>
              </div></td>
            </tr>
          ))}</tbody>
        </table></div>
      )}
    </section>
  );
}
