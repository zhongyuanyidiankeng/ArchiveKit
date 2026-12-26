interface ShellActions {
  pickDirectory(): Promise<string>
  extract(path: string, destination: string): Promise<void>
  open(path: string): Promise<void>
  compress(paths: string[]): void
}

export async function handleShellLaunch(
  { action, paths }: { action: string; paths: string[] },
  handlers: ShellActions,
): Promise<void> {
  if (!paths.length) return
  if (action === 'compress-dialog') {
    handlers.compress(paths)
  } else if (action === 'extract-dialog') {
    const destination = await handlers.pickDirectory()
    if (!destination) return
    for (const path of paths) await handlers.extract(path, destination)
  } else if (action === 'open') {
    await handlers.open(paths[0])
  }
}
