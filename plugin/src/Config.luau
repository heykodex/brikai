--!strict
return {
	Version = "0.2.0",
	Protocol = 1,
	FirstPort = 38917,
	LastPort = 38926,
	-- How long the app may hold a status request open before answering "nothing changed".
	PollWaitSeconds = 20,
	JobWaitSeconds = 20,
	PingIntervalSeconds = 5,
	RetryDelaySeconds = 3,
	PairPollSeconds = 1,
}
