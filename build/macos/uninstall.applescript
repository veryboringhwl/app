on fileExists(filePath)
	try
		set fileAlias to POSIX file filePath as alias
		return true
	on error
		return false
	end try
end fileExists

on run
	set appPath to "/Applications/Spicetify.app"
	try
		set appPath to POSIX path of (path to application "Spicetify")
	end try

	if not fileExists(appPath) then
		try
			set appAlias to choose file with prompt "Select Spicetify.app to uninstall" default location (path to applications folder)
			set appPath to POSIX path of appAlias
		on error
			return
		end try
	end if

	if appPath ends with "/" then
		set appPath to text 1 thru -2 of appPath
	end if

	set binPath to appPath & "/Contents/MacOS/spicetify"
	if not fileExists(binPath) then
		display dialog "Could not find the Spicetify binary inside " & appPath buttons {"OK"} default button "OK" with icon stop
		return
	end if

	try
		do shell script quoted form of binPath & " uninstall --yes"
	on error errMsg
		display dialog "Spicetify uninstall failed: " & errMsg buttons {"OK"} default button "OK" with icon stop
		return
	end try

	try
		do shell script "rm -rf " & quoted form of appPath
	on error errMsg
		display dialog "Spicetify was uninstalled, but the app could not be removed: " & errMsg buttons {"OK"} default button "OK" with icon stop
		return
	end try

	display dialog "Spicetify has been uninstalled." buttons {"OK"} default button "OK" with icon note
end run
