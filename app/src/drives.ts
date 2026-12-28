/** Where each game is, by its id. Usually one folder; Minecraft can have several. */
export type Folders = Record<string, string[]>;

/** Whether a game has a folder on a drive, such as "C:". */
export const onDrive = (folders: string[] | undefined, drive: string) =>
  !!folders?.some((f) => f.slice(0, drive.length + 1).toUpperCase() === `${drive.toUpperCase()}\\`);
