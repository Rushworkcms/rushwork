/** Looks like a link, but changes this page instead of leading to another one. */
export function LinkButton(props) {
  return (
    <button
      type="button"
      className="min-h-6 rounded-md text-left underline decoration-control underline-offset-[3px] hover:decoration-foreground"
      {...props}
    />
  );
}
