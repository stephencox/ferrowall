import { useState } from "react";
import { postJson } from "../lib/api.js";

// Runs one value through a model field type on the Rust side (/api/demo/check).
export function Try({ samples }) {
  const [picked, setPicked] = useState(0);
  const sample = samples[picked] ?? samples[0];
  const [value, setValue] = useState(sample.value);
  const [result, setResult] = useState(null);
  const [error, setError] = useState("");

  function choose(index) {
    setPicked(index);
    setValue(samples[index].value);
    setResult(null);
    setError("");
  }

  async function check(event) {
    event.preventDefault();
    setError("");
    const data = await postJson("/api/demo/check", { type: sample.type, value, siblings: sample.siblings ?? {} });
    if (data.errorMessage) {
      setResult(null);
      setError(data.errorMessage);
      return;
    }
    setResult(data);
  }

  return (
    <form onSubmit={check}>
      <div className="segmented" role="tablist">
        {samples.map((item, index) => (
          <button key={item.label} type="button" role="tab" aria-selected={index === picked} onClick={() => choose(index)}>
            {item.label}
          </button>
        ))}
      </div>
      <label>
        <code>{sample.type}</code>
        <input value={value} onChange={(event) => setValue(event.target.value)} />
      </label>
      <button type="submit">Check</button>
      {error ? <p className="error">{error}</p> : null}
      {result ? (
        <p className={result.ok ? "ok" : "error"}>{result.ok ? `Valid. Stored as ${result.stored ?? ""}.` : result.messages.join(" ")}</p>
      ) : null}
    </form>
  );
}
