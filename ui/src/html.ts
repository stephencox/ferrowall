// Text the API escaped for a session client (Mvc\Response: htmlspecialchars), back to what
// it says, as the stock JS's htmlDecode() reads it through a textarea: entities are decoded
// and nothing is parsed as markup.
export function decodeEntities(text: string): string {
  if (!text.includes("&")) return text;
  const area = document.createElement("textarea");
  area.innerHTML = text;
  return area.value;
}
