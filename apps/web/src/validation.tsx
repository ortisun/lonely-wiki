import { type ComponentProps, createContext, useContext, useId, useState } from "react";

import { Icon } from "./icons.tsx";
import { t } from "./words.ts";

const Submitted = createContext(false);

/** Fields describe their errors as they render. Reveal them together on submit, in DOM
 * order, even if the user never entered a field. No native validation popups. */
export function Form({ onSubmit, children, ...props }: ComponentProps<"form">) {
  const [submitted, show] = useState(false);
  return <form {...props} noValidate onSubmit={(event) => {
    const first = event.currentTarget.querySelector<HTMLInputElement>("[data-field-error]");
    show(!!first);
    if (first) {
      event.preventDefault();
      first.focus();
      first.scrollIntoView({ block: "nearest" });
      return;
    }
    onSubmit?.(event);
  }}>
    <Submitted value={submitted}>{children}</Submitted>
  </form>;
}

type Rules = Pick<ComponentProps<"input">, "value" | "required" | "type" | "minLength" | "maxLength" | "disabled" | "readOnly" | "autoComplete">;

function problem({ value, type, required, minLength, maxLength, autoComplete, readOnly, disabled }: Rules): string {
  if (readOnly || disabled) return "";
  const raw = String(value ?? "");
  const text = type === "password" || autoComplete?.includes("password") ? raw : raw.trim();
  if (!text) return required ? t("Fill in this field.") : "";
  if (type === "email" && !/^[a-z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)*$/i.test(text)) return t("Enter an email such as name@example.com.");
  if (type === "url" && (!/^https?:\/\//i.test(text) || !URL.canParse(text))) return t("Enter a full address such as https://example.com.");
  if (minLength && raw.length < minLength) return t("Use at least {min} characters.", { min: minLength });
  if (maxLength && raw.length > maxLength) return t("Use at most {max} characters.", { max: maxLength });
  return "";
}

/** A compound field (password, path or combobox) can put its message below all its parts. */
export function useIssue(rules: Rules) {
  const id = useId();
  const submitted = useContext(Submitted);
  const [touched, touch] = useState(false);
  const message = problem(rules);
  const visible = !!message && (submitted || (touched && !!rules.value));
  return {
    input: {
      "data-field-error": message ? true : undefined,
      "aria-invalid": visible || undefined,
      "aria-describedby": visible ? id : undefined,
      onBlur: () => { touch(!!rules.value); },
    },
    issue: visible && <span className="field-issue" id={id} role="alert">
      <Icon name="alert" size={15} />{message}
    </span>,
  };
}

export function Field({ label, ...props }: ComponentProps<"input"> & { label?: string }) {
  const { input, issue } = useIssue(props);
  const description = [props["aria-describedby"], input["aria-describedby"]].filter(Boolean).join(" ");
  const field = <input {...props} {...input} aria-describedby={description || undefined} aria-invalid={input["aria-invalid"] || props["aria-invalid"]}
    onBlur={(event) => { input.onBlur(); props.onBlur?.(event); }} />;
  return label ? <div><label>{label}{field}</label>{issue}</div> : <>{field}{issue}</>;
}
