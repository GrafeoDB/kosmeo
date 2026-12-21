// ?part=select: the kit's Select as an app's forms use it: without a label of its own inside a UI SDK Field (a description,
// and options with a detail line), disabled with its own label, and named by aria-label alone
import { Field, FieldDescription, FieldLabel } from "@ui-sdk/react/field";
import { useState } from "react";
import { Select, type SelectOption } from "../src/index.ts";

const ROLES: SelectOption[] = [
  { value: "admin", label: "Admin", detail: "Every database, and the tokens" },
  { value: "writer", label: "Writer", detail: "Reads and writes the databases it is given" },
  { value: "reader", label: "Reader", detail: "Reads the databases it is given" },
];
const LANGUAGES: SelectOption[] = [
  { value: "gql", label: "GQL" },
  { value: "cypher", label: "Cypher" },
  { value: "sparql", label: "SPARQL" },
];

export function SelectPart() {
  const [role, setRole] = useState<string | null>(null);
  const [language, setLanguage] = useState<string | null>("gql");
  return (
    <div className="demo-canvas demo-form">
      <Field className="demo-field">
        <FieldLabel>Role</FieldLabel>
        <Select options={ROLES} value={role} onChange={setRole} placeholder="Pick a role" />
        <FieldDescription className="demo-hint">What the token may do.</FieldDescription>
      </Field>
      <Select label="Storage" options={[{ value: "memory", label: "In memory" }]} value="memory" onChange={() => {}} disabled />
      <Select aria-label="Query language" options={LANGUAGES} value={language} onChange={setLanguage} size="sm" />
    </div>
  );
}
