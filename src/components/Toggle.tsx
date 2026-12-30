interface ToggleProps {
  id: string;
  checked: boolean;
  onChange: (value: boolean) => void;
  disabled?: boolean;
  label: string;
  description?: string;
  last?: boolean;
}

export function Toggle({ id, checked, onChange, disabled = false, label, description, last = false }: ToggleProps) {
  const toggle = () => {
    if (!disabled) onChange(!checked);
  };

  return (
    <div className={`flex items-start justify-between gap-5 py-4 first:pt-0 ${last ? "pb-0" : ""}`}>
      <div className="min-w-0">
        <span
          id={`${id}-label`}
          onClick={toggle}
          className={`block select-none text-[13.5px] font-medium text-slate-100 ${
            disabled ? "cursor-default opacity-70" : "cursor-pointer"
          }`}
        >
          {label}
        </span>
        {description ? (
          <p id={`${id}-desc`} className="mt-1 text-[12.5px] leading-relaxed text-slate-400">
            {description}
          </p>
        ) : null}
      </div>
      <button
        id={id}
        type="button"
        role="switch"
        aria-checked={checked}
        aria-labelledby={`${id}-label`}
        aria-describedby={description ? `${id}-desc` : undefined}
        disabled={disabled}
        onClick={toggle}
        className={`relative mt-0.5 inline-flex h-6 w-11 shrink-0 items-center rounded-full border transition-colors duration-300 focus:outline-none focus-visible:ring-2 focus-visible:ring-indigo-300/70 focus-visible:ring-offset-2 focus-visible:ring-offset-[#11141c] disabled:opacity-60 ${
          checked ? "border-indigo-400/50 bg-indigo-500" : "border-white/10 bg-white/10"
        }`}
      >
        <span
          className={`inline-block h-[18px] w-[18px] rounded-full bg-white shadow-[0_2px_6px_rgba(0,0,0,0.45)] transition-transform duration-300 ${
            checked ? "translate-x-[22px]" : "translate-x-[2px]"
          }`}
        />
      </button>
    </div>
  );
}
