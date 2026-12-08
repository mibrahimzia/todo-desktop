module.exports = {
  version: "2.0",
  title: "TODO",
  description: "Minimalist checklist app with custom aspect-ratio backgrounds and MCP server",
  icon: "../assets/logo.svg",
  menu: async (kernel, info) => {
    let installed = info.exists("app/TODO.exe");
    if (!installed) {
      return [{ default: true, icon: "fa-solid fa-download", text: "Install", href: "install.js" }];
    }
    return [
      { default: true, icon: "fa-solid fa-play", text: "Launch App", href: "start.js" },
      { icon: "fa-solid fa-rotate", text: "Update", href: "update.js" }
    ];
  }
};
