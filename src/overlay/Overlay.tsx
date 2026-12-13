document.documentElement.dataset.view = "cursor";
document.documentElement.removeAttribute("data-misty-booting");

const cursor = document.getElementById("cursor-view");
if (cursor instanceof HTMLTemplateElement)
  document.body.replaceChildren(cursor.content.cloneNode(true));

export {};
