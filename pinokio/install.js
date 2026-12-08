module.exports = {
  run: [
    {
      method: "shell.run",
      params: {
        message: [
          "mkdir app",
          "curl -L -o app/TODO.exe https://github.com/mibrahimzia/todo-desktop/releases/latest/download/TODO.exe"
        ]
      }
    }
  ]
};
