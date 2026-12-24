# Testing only a person can do

Everything else is in `docs/VALIDATION-REPORT.md`. Use invented files only. The ones named here are in `tests\fixtures`.

## 1. Install and first use

1. Double-click the installer and follow its pages.
2. Turn off the network, then open **Prism Transfer** from the Start menu.
3. Drag `example-study.sav` onto the window.
4. Under **To**, type `stata` and press Enter. Click **Transfer**.
5. Click **Open folder**. The new file should be there.
6. Click **Choose file** and pick a file with the Windows file window.
7. Turn the network on, open **Help**, and click **Check for updates**. Your browser should open the download page.

## 2. Saved transfer

1. Choose `example-study.sav` and a format. Open **More options**, then **Saved transfers**, and save it to the desktop.
2. Close the program and double-click the saved file. The window should open ready, and wait for you.
3. In **Saved transfers**, save it once more, this time to your Documents folder. Move that file to the desktop, close the program, and double-click it. The window should ask before it saves outside the desktop.

## 3. Screen reader and keyboard

1. Start NVDA or Narrator, and put the mouse away.
2. Do part 1 with the keyboard only. Ctrl+O chooses a file.
3. Listen for: the name of every control, the number of formats found while you type, the note about what changes, and the result.
4. Open each section of **More options** and the **Help** window. Esc should close Help and put you back where you were.

## 4. QualCoder, MAXQDA and NVivo

Done once, for 0.1.4 on 2026-12-23, with QualCoder 4.0 and invented interviews. Two transcripts, and a project with 5 codes and 4 codings, came in with every text, code and coding right. A project exported from QualCoder had its codings a few letters off, and Prism Transfer put all 4 back on their words. QualCoder takes the names of the cases and not which turns belong to them, and it picks its own nearest colors. Do these steps again after a change to projects.

On the same day the project with codes also went into MAXQDA 27.0.1 and NVivo 15.7 and came back out, with every text, code and coding right both times. Both opened the two transcripts as well. The table made from an NVivo project had empty cells for its cases. This was put right in 0.1.5. NVivo also gave each speaker their passages when a trial file listed the speakers as codes. The project that 0.1.5 writes with "For NVivo: write each case as a code too" is the same as that trial file, apart from the identifiers of the codings. The 0.1.5 file itself has not been opened in NVivo yet.

1. In QualCoder 4.0, open a small invented project with a few codes, and export it as a REFI-QDA project.
2. In Prism Transfer, choose that `.qdpx`, choose **QDA project** under **To**, and click **Transfer**.
3. In QualCoder, import the new file. Every coding should be on the same words.
4. Choose two transcripts together in Prism Transfer, make a `.qdpx`, and import that as well.
5. For NVivo, open **More options**, then **Format settings**, tick **For NVivo: write each case as a code too** and make the project again. In NVivo, **Cases** should show 2 references for each speaker, and **Codes** should not list the speakers.

## 5. SAS value labels

No file for this could be made without SAS.

1. In SAS, make a small invented dataset with a format of your own, and save the `.sas7bdat` and the `.sas7bcat` with the same name in one folder.
2. Convert the `.sas7bdat` to **Delimited text**. The labels file beside it should hold your labels.

## 6. SPSS, Stata, JASP and Excel

1. Open a file made by Prism Transfer in each program you have.
2. Look at the labels, the missing codes, the dates and the long text in `essay`.
3. Choose a `.jasp` file saved by a current JASP, and an old `.xls` file.

## 7. On a Mac

GitHub tests the Mac version and opens it once. Nobody has used it by hand yet.

1. Open the `.dmg`, agree to the licence, and drag **Prism Transfer** to Applications.
2. Do parts 1 and 2 above, with Cmd in place of Ctrl and the Finder in place of the Windows file window.
3. With the program open, double-click a saved transfer in the Finder. The open window should show it.
