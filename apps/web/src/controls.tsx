import { type InputHTMLAttributes, useId, useState } from "react";
import { Button, Label, ListBox, ListBoxItem, Menu, MenuItem, MenuTrigger, Popover, Select, SelectValue } from "react-aria-components";

import { Icon, type IconName } from "./icons.tsx";
import { useIssue } from "./validation.tsx";
import { t } from "./words.ts";

interface Option {
  value: string;
  label: string;
  icon?: IconName;
  detail?: string;
  disabled?: boolean;
}

interface PickerProps {
  label: string;
  value: string;
  options: Option[];
  onChange: (value: string) => void;
  disabled?: boolean;
  autoFocus?: boolean;
  portal?: Element | null;
}

/** An empty value is a real choice (the whole wiki, a blank template, all relations). */
export function Picker({ label, value, options, onChange, disabled, autoFocus, portal }: PickerProps) {
  const current = options.find((item) => item.value === value);
  return (
    <Select className="picker" value={"v" + value} isDisabled={disabled} autoFocus={autoFocus}
      onChange={(key) => { if (key !== null) onChange(String(key).slice(1)); }}>
      <Label>{label}</Label>
      <Button className="picker-button">
        {current?.icon && <Icon name={current.icon} />}
        <SelectValue>{() => <span title={current?.detail || current?.label}>{current?.label}</span>}</SelectValue>
        <Icon name="chevron" size={14} />
      </Button>
      <Popover className="choices-popover" offset={6} UNSTABLE_portalContainer={portal ?? undefined}>
        <ListBox className="picker-list">
          {options.map((item) => (
            <ListBoxItem className="picker-item" key={item.value} id={"v" + item.value} textValue={item.label} isDisabled={item.disabled}>
              {item.icon && <Icon name={item.icon} />}
              <span>{item.label}{item.detail && <small>{item.detail}</small>}</span>
              <Icon name="check" />
            </ListBoxItem>
          ))}
        </ListBox>
      </Popover>
    </Select>
  );
}

interface Action {
  label: string;
  icon: IconName;
  run: () => void;
  danger?: boolean;
}

export function ActionMenu({ actions }: { actions: Action[] }) {
  return (
    <MenuTrigger>
      <Button className="quiet-button more-actions" aria-label={t("More actions")}>
        <Icon name="more" size={18} /><span>{t("More actions")}</span>
      </Button>
      <Popover className="choices-popover" placement="bottom end" offset={6}>
        <Menu className="action-menu" aria-label={t("More actions")}>
          {actions.map(({ label, icon, run, danger }) =>
            <MenuItem className={danger ? "menu-action destructive" : "menu-action"} key={icon} id={icon} onAction={run} textValue={label}>
              <Icon name={icon} />{label}
            </MenuItem>)}
        </Menu>
      </Popover>
    </MenuTrigger>
  );
}

export function PasswordField({ title, ...props }: InputHTMLAttributes<HTMLInputElement> & { title: string }) {
  const id = useId();
  const { input, issue } = useIssue({ ...props, type: "password" });
  const [visible, show] = useState(false);
  const label = visible ? t("Hide password") : t("Show password");
  return <div className="secret-field">
    <label htmlFor={id}>{title}</label>
    <span>
      <input id={id} {...props} {...input} type={visible ? "text" : "password"} />
      <button className="icon-button" type="button" title={label} aria-label={label} onClick={() => show(!visible)}>
        <Icon name={visible ? "eyeOff" : "eye"} size={18} />
      </button>
    </span>
    {issue}
  </div>;
}
