import { ProjectNotFound } from "@/components/project/project-not-found";
import { StudioShell } from "@/components/studio/studio-shell";

export default function NotFound() {
  return (
    <StudioShell>
      <ProjectNotFound />
    </StudioShell>
  );
}
