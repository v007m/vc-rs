package vc

// FakeNS holds the fake data generators, named as in the template language: Fake.Person.FullName()
// is `${fake.person.fullName}`. A generator's arguments are literals, as a pipe's are.
type FakeNS struct {
	// Person is `fake.person.*`.
	Person FakePerson
	// Internet is `fake.internet.*`.
	Internet FakeInternet
	// Phone is `fake.phone.*`.
	Phone FakePhone
	// Location is `fake.location.*`.
	Location FakeLocation
	// String is `fake.string.*`.
	String FakeString
	// Lorem is `fake.lorem.*`.
	Lorem FakeLorem
	// Number is `fake.number.*`.
	Number FakeNumber
	// Commerce is `fake.commerce.*`.
	Commerce FakeCommerce
	// Date is `fake.date.*`.
	Date FakeDate
	// Helpers is `fake.helpers.*`.
	Helpers FakeHelpers
}

// Fake is the fake data generators.
var Fake FakeNS

func fake(name string, args []any) Template {
	call, err := pipeCall("fake."+name, args)
	return Template{expr: call, err: err}
}

// Email is `${fake.internet.email}`.
func (FakeNS) Email(args ...any) Template { return fake("internet.email", args) }

// FakePerson is the `fake.person` generators.
type FakePerson struct{}

// FullName is `${fake.person.fullName}`.
func (FakePerson) FullName(args ...any) Template { return fake("person.fullName", args) }

// FirstName is `${fake.person.firstName}`.
func (FakePerson) FirstName(args ...any) Template { return fake("person.firstName", args) }

// JobTitle is `${fake.person.jobTitle}`.
func (FakePerson) JobTitle(args ...any) Template { return fake("person.jobTitle", args) }

// FakeInternet is the `fake.internet` generators.
type FakeInternet struct{}

// Email is `${fake.internet.email}`.
func (FakeInternet) Email(args ...any) Template { return fake("internet.email", args) }

// Username is `${fake.internet.username}`.
func (FakeInternet) Username(args ...any) Template { return fake("internet.username", args) }

// FakePhone is the `fake.phone` generators.
type FakePhone struct{}

// Number is `${fake.phone.number}`.
func (FakePhone) Number(args ...any) Template { return fake("phone.number", args) }

// FakeLocation is the `fake.location` generators.
type FakeLocation struct{}

// StreetAddress is `${fake.location.streetAddress}`.
func (FakeLocation) StreetAddress(args ...any) Template { return fake("location.streetAddress", args) }

// City is `${fake.location.city}`.
func (FakeLocation) City(args ...any) Template { return fake("location.city", args) }

// ZipCode is `${fake.location.zipCode}`.
func (FakeLocation) ZipCode(args ...any) Template { return fake("location.zipCode", args) }

// Country is `${fake.location.country}`.
func (FakeLocation) Country(args ...any) Template { return fake("location.country", args) }

// CountryCode is `${fake.location.countryCode}`.
func (FakeLocation) CountryCode(args ...any) Template { return fake("location.countryCode", args) }

// FakeString is the `fake.string` generators.
type FakeString struct{}

// UUID is `${fake.string.uuid}`.
func (FakeString) UUID(args ...any) Template { return fake("string.uuid", args) }

// Alphanumeric is `${fake.string.alphanumeric}`.
func (FakeString) Alphanumeric(args ...any) Template { return fake("string.alphanumeric", args) }

// FromRegExp is `${fake.string.fromRegExp}`.
func (FakeString) FromRegExp(args ...any) Template { return fake("string.fromRegExp", args) }

// FakeLorem is the `fake.lorem` generators.
type FakeLorem struct{}

// Word is `${fake.lorem.word}`.
func (FakeLorem) Word(args ...any) Template { return fake("lorem.word", args) }

// Words is `${fake.lorem.words}`.
func (FakeLorem) Words(args ...any) Template { return fake("lorem.words", args) }

// Sentence is `${fake.lorem.sentence}`.
func (FakeLorem) Sentence(args ...any) Template { return fake("lorem.sentence", args) }

// Paragraphs is `${fake.lorem.paragraphs}`.
func (FakeLorem) Paragraphs(args ...any) Template { return fake("lorem.paragraphs", args) }

// FakeNumber is the `fake.number` generators.
type FakeNumber struct{}

// Int is `${fake.number.int}`.
func (FakeNumber) Int(args ...any) Template { return fake("number.int", args) }

// Float is `${fake.number.float}`.
func (FakeNumber) Float(args ...any) Template { return fake("number.float", args) }

// FakeCommerce is the `fake.commerce` generators.
type FakeCommerce struct{}

// Price is `${fake.commerce.price}`.
func (FakeCommerce) Price(args ...any) Template { return fake("commerce.price", args) }

// FakeDate is the `fake.date` generators.
type FakeDate struct{}

// Past is `${fake.date.past}`.
func (FakeDate) Past(args ...any) Template { return fake("date.past", args) }

// Future is `${fake.date.future}`.
func (FakeDate) Future(args ...any) Template { return fake("date.future", args) }

// Recent is `${fake.date.recent}`.
func (FakeDate) Recent(args ...any) Template { return fake("date.recent", args) }

// FakeHelpers is the `fake.helpers` generators.
type FakeHelpers struct{}

// ArrayElement is `${fake.helpers.arrayElement}`.
func (FakeHelpers) ArrayElement(args ...any) Template { return fake("helpers.arrayElement", args) }
