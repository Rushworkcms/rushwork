import { PERMISSION_GROUPS } from "@/lib/permissions";

/** The same words as on the role page, so the two never say something different. */
export function PermissionTable() {
  return (
    <div className="my-5 overflow-x-auto" tabIndex={0} role="group" aria-label="Permissions">
      <table className="w-full border-collapse text-left">
        <thead>
          <tr>
            <th className="border-b py-2 pr-6 text-sm font-normal text-muted">Permission</th>
            <th className="border-b py-2 text-sm font-normal text-muted">Allows</th>
          </tr>
        </thead>
        <tbody>
          {PERMISSION_GROUPS.flatMap(({ items }) => items).map(([key, text]) => (
            <tr key={key}>
              <td className="border-b py-2.5 pr-6 align-top">
                <code className="docs-code">{key}</code>
              </td>
              <td className="border-b py-2.5 align-top">{text}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
