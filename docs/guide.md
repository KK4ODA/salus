# Using Salus

## The first run

1. Read the disclaimer and accept it.
2. Choose a password of at least 12 characters. Several unrelated words work well.
3. Write the recovery key on paper, twice, and type it once to check your copy. Salus does not show it again.

If you lose the password, the recovery key opens the archive. If you lose both, nobody can.

## Bringing records in

Choose **Import**, and select as many files as you like. They wait in the **Inbox**, where Salus shows the title, date, kind and person it read, and where. Correct what is wrong, then choose **File document**. *File complete ones* files every document that has a date and a kind and is not a possible double.

| Kind of file | What Salus does |
|---|---|
| PDF with text, plain text, HTML, XML records (CCD) | Shows it, searches its words |
| Photo or scan: JPEG, PNG, TIFF, PDF without text | Shows it. Search finds only the details you enter |
| Word and other formats | Keeps it. Save a copy to open it |
| ZIP | Refuses it. Extract it first |

An **import folder** saves the choosing: Salus takes new files from it while unlocked, and never changes or deletes them.

## Your care team from Obsidian

Under **Care team**, choose the one note that lists your physicians. Salus reads headings, lists and tables, then shows what it found. Nothing is added before you confirm. Salus reads only this note, and only when you choose it. It never writes to it.

## Updates for your primary care physician

Under **Care coordination**, Salus lists visits to everyone but your primary care physician, whom you set in the care team. A visit gets there when you add it, when you import a calendar file, or from a filed summary.

1. **File the summary.** Without one, Salus waits seven days, then offers a draft that says it is incomplete. You can also add your own notes.
2. **Review.** Salus copies statements from the filed records and never writes any of its own. The right side shows where each one comes from. Untick what you do not want to share, change the words, choose the files.
3. **Approve.** The first time, and whenever the name, practice or portal changes, you confirm the recipient. An approval is for these exact words and files.
4. **Send it yourself.** Copy the message, open the portal, paste, attach, check the recipient, and send.
5. **Tell Salus.** It cannot see what happened in the portal, so it asks. Until you answer, it prepares nothing more for this visit.

![A message ready for approval, with the recipient, the files and the source of each statement beside it. All records shown are invented.](pictures/update.png)

When a result arrives later, link it to the test that was ordered. Salus then offers a short message with only what is new.

Portals differ between practices. Two patient guides for FollowMyHealth name a limit of [1,000 characters](https://www.seamar.org/dl/fmh/FollowMyHealth%20Sending%20a%20Message_Phone.pdf) and [JPG or PNG files only](https://lalgbtcenter.org/wp-content/uploads/2023/07/Patient_Upload_Images_and_sending_to_Provider_in_FMH_Patient_Portal.pdf). See what yours allows. Under **Preferences** you can enter the limit, and *Save as pictures* makes a picture of each page.

To get a calendar file, export your calendar as ICS from Outlook or Google. Salus shows entries that look like medical appointments, and adds only those you tick. The title of an entry goes into your private note.

For routine visits, such as dental cleanings, tick *Visits here are routine* in the person's details.

## Garmin measurements

Under **Garmin**, start with the export. It holds your whole history and needs no key.

1. Ask for it at [garmin.com/account/datamanagement](https://www.garmin.com/account/datamanagement/), under *Export Your Data*. Garmin sends a link by mail.
2. Save the ZIP file on your PC, and choose it in Salus. Do not extract it.
3. Keep the file somewhere safe, or delete it. It also holds the places of your exercise.

To get new days without another export, choose **Connect**. The window says where in Garmin Connect to make a key. The key can read your Garmin account, so give it to nobody. The first fetch takes a few minutes. A key lasts a year at most, and Salus reminds you two weeks before the day that you entered.

**Health trends** shows a dot for each day, and a line for the mean of seven days. Choose a chart to see it larger, with what is usual for you and every value as a table. A gap means that there is no value, never a zero.

![Health trends with charts of heart rate and sleep. All measurements shown are invented.](pictures/trends.png)

**Before and after** compares the days around a visit, a procedure, a hospital stay or a day that you mark. A difference does not show that the event caused it. With values on fewer than a third of the days, Salus gives no difference.

Watches estimate. Sleep stages, stress and oxygen are not medical measurements. Discuss them with your physician before you change anything.

## Backups

Under **Backup and archive**, choose a folder for the daily backup. A folder in Dropbox also survives the loss of the PC. Add an external drive that you keep elsewhere.

Try a restore once, before you need it: lock Salus, choose **Restore a backup**, and pick the latest file. The archive you had is set aside, not deleted.

## Copies in a Cryptomator vault

This gives you the originals as ordinary files in Dropbox, encrypted, that open on any device with Cryptomator.

1. Install [WinFsp](https://winfsp.dev) and unpack [Cryptomator's command line program](https://github.com/cryptomator/cli/releases) to a folder that stays.
2. Make a vault with the Cryptomator app, inside Dropbox.
3. In Salus, choose `cryptomator-cli.exe`, then the vault's folder, then enter its password.

Lock the vault in the Cryptomator app while Salus fills it. Salus opens the vault for the time it takes to copy, and locks it again.
