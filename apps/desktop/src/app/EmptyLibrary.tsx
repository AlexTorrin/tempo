import { Library } from "lucide-react";
import { text } from "../shared/i18n";

export function EmptyLibrary({
  description = text.description,
}: {
  description?: string;
}) {
  return (
    <section className="empty">
      <Library aria-hidden size={36} />
      <h2>{text.empty}</h2>
      <p>{description}</p>
    </section>
  );
}
